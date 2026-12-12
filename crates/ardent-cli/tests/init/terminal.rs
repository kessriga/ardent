use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Child, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{self, Pid, Signal};

use rustix::termios::{self, LocalModes};

use crate::common::{create_project, snapshot, temp_dir};
use crate::pty::{self, open_terminal, resize_to};
use crate::release::stage_release;
use ardent_core::config::Config;
use ardent_core::layout::LOCK_FILE;

fn interact(
    project: &Path,
    rows: u16,
    input: impl FnOnce(&mut File, &Child) -> io::Result<()>,
) -> io::Result<(ExitStatus, String)> {
    let home = temp_dir()?;
    let release = stage_release()?;
    interact_with_home(project, rows, home.path(), release.executable(), input)
}

fn interact_with_home(
    project: &Path,
    rows: u16,
    home: &Path,
    binary: &Path,
    input: impl FnOnce(&mut File, &Child) -> io::Result<()>,
) -> io::Result<(ExitStatus, String)> {
    let (mut master, slave) = open_terminal(rows)?;
    let input_modes = LocalModes::ICANON | LocalModes::ISIG | LocalModes::ECHO;
    let initial_modes = termios::tcgetattr(&slave)?.local_modes & input_modes;
    let mut child = pty::ardent_command(binary)
        .arg("init")
        .env("XDG_CONFIG_HOME", home)
        .current_dir(project)
        .stdin(slave.try_clone()?)
        .stderr(slave.try_clone()?)
        .stdout(Stdio::null())
        .spawn()?;
    let mut bytes = Vec::new();
    let mut send = Some(input);
    let start = Instant::now();
    let status = loop {
        let status = child.try_wait()?;
        match master.read_to_end(&mut bytes) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {}
            Err(err) => return Err(err),
        }
        if let Some(status) = status {
            break status;
        }
        if !termios::tcgetattr(&slave)?
            .local_modes
            .contains(LocalModes::ICANON)
            && let Some(send) = send.take()
        {
            send(&mut master, &child)?;
        }
        let timeout = if send.is_some()
            || !termios::tcgetattr(&slave)?
                .local_modes
                .contains(LocalModes::ICANON)
        {
            Duration::from_secs(10)
        } else {
            Duration::from_secs(120)
        };
        if start.elapsed() > timeout {
            child.kill()?;
            child.wait()?;
            return Err(io::Error::other(format!(
                "picker timed out: {}",
                String::from_utf8_lossy(&bytes)
            )));
        }
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(
        termios::tcgetattr(&slave)?.local_modes & input_modes,
        initial_modes
    );
    Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
}

#[test]
fn interrupt_leaves_the_cursor_visible_and_creates_no_project() -> io::Result<()> {
    let project = temp_dir()?;
    let (status, output) = interact(project.path(), 24, |terminal, _| {
        terminal.write_all(b"\x03")
    })?;
    assert_eq!(status.code(), Some(1), "{status}: {output}");
    assert!(output.contains("cancelled"), "{output}");
    assert!(
        output.rfind("\x1b[?25l") <= output.rfind("\x1b[?25h"),
        "{output}"
    );
    assert!(!project.path().join(".ardent").exists());
    Ok(())
}

#[test]
fn refuses_a_parent_project_created_during_selection() -> io::Result<()> {
    let parent = temp_dir()?;
    let child = parent.path().join("child");
    fs::create_dir(&child)?;
    let (status, output) = interact(&child, 24, |terminal, _| {
        fs::create_dir(parent.path().join(".ardent"))?;
        terminal.write_all(b"\r")
    })?;
    assert_eq!(status.code(), Some(1), "{status}: {output}");
    assert!(
        output.contains(&format!(
            "inside the Ardent project at {}",
            parent.path().canonicalize()?.display()
        )),
        "{output}"
    );
    assert!(!child.join(".ardent").exists());
    Ok(())
}

#[test]
fn refuses_a_working_directory_replaced_during_selection() -> io::Result<()> {
    let parent = temp_dir()?;
    let project = parent.path().join("checkout");
    let moved = parent.path().join("moved");
    fs::create_dir(&project)?;
    let (status, output) = interact(&project, 24, |terminal, _| {
        fs::rename(&project, &moved)?;
        fs::create_dir(&project)?;
        terminal.write_all(b"\r")
    })?;
    assert!(!status.success(), "{status}: {output}");
    assert!(
        output.contains("moved during plugin selection"),
        "{status}: {output}"
    );
    assert!(!project.join(".ardent").exists());
    assert!(!moved.join(".ardent").exists());
    Ok(())
}

#[test]
fn termination_signals_restore_the_terminal() -> io::Result<()> {
    for signal in [Signal::TERM, Signal::INT, Signal::HUP] {
        let project = temp_dir()?;
        let (status, _) = interact(project.path(), 24, |_, child| {
            let pid = Pid::from_child(child);
            Ok(process::kill_process(pid, signal)?)
        })?;
        assert_eq!(status.signal(), Some(signal.as_raw()));
        assert!(!project.path().join(".ardent").exists());
    }
    Ok(())
}

#[test]
fn fresh_init_starts_unchecked_and_uses_selected_user_packages()
-> Result<(), Box<dyn std::error::Error>> {
    let release = stage_release()?;
    let home = temp_dir()?;
    // Release sources and the user installation may both live behind a linked XDG directory.
    let user = temp_dir()?;
    fs::rename(release.path().join("plugins"), user.path().join("plugins"))?;
    std::os::unix::fs::symlink(user.path(), home.path().join("ardent"))?;
    let before = snapshot(user.path())?;
    for keys in [b"\r".as_slice(), b"\x1b[B\x1b[B\x1b[B \x1b[B \r"] {
        let project = temp_dir()?;
        fs::write(project.path().join("main.rs"), "fn main() {}\n")?;
        fs::write(project.path().join("readme.md"), "# Heading\n")?;
        fs::write(project.path().join("config.yml"), "server: api\n")?;
        let (status, output) = interact_with_home(
            project.path(),
            24,
            home.path(),
            release.executable(),
            |term, _| term.write_all(keys),
        )?;
        assert!(status.success(), "{output}");
        assert!(
            output.contains("Enabled plugins")
                && output.contains("[ ] markdown")
                && output.contains("[ ] datetime")
                && output.contains("[ ] markdown-task")
                && output.contains("[ ] rust")
                && output.contains("[ ] yaml"),
            "{output}"
        );
        assert!(!output.contains("install them"), "{output}");
        let root = project.path().join(".ardent");
        assert_eq!(fs::read_dir(&root)?.count(), 2);
        assert_eq!(
            fs::read_to_string(root.join(".gitignore"))?,
            "/cache/\n/.pending-workspace-edit.yaml\n/.workspace-moves/\n"
        );
        let config = Config::from_yaml(&fs::read_to_string(root.join("config.yaml"))?)?;
        assert_eq!(snapshot(user.path())?, before);
        if keys == b"\r" {
            assert!(config.formats.is_empty() && config.views.is_empty());
        } else {
            assert_eq!(config.formats.keys().collect::<Vec<_>>(), ["rust", "yaml"]);
            let sync = crate::common::ardent_command(release.executable())
                .arg("sync")
                .env("XDG_CONFIG_HOME", home.path())
                .current_dir(project.path())
                .output()?;
            assert!(
                sync.status.success(),
                "{}",
                String::from_utf8_lossy(&sync.stderr)
            );
            assert!(root.join("cache/files/main.rs/structure.yaml").is_file());
            assert!(root.join("cache/files/config.yml/structure.yaml").is_file());
            assert!(!root.join("cache/files/readme.md").exists());
        }
    }
    Ok(())
}

#[test]
fn handles_an_empty_catalog_and_navigation_in_a_short_terminal() -> io::Result<()> {
    let project = temp_dir()?;
    let (status, output) = interact(project.path(), 2, |term, _| {
        resize_to(term, 2, 14)?;
        term.write_all(b"jka \r")
    })?;
    assert!(status.success(), "{status}: {output}");
    assert!(
        !output.contains("[ ] rust") && !output.contains("[ ] markdown"),
        "{output}"
    );
    Ok(())
}

#[test]
fn repeat_init_preserves_overrides_missing_entries_and_source_packages()
-> Result<(), Box<dyn std::error::Error>> {
    let release = stage_release()?;
    let project = temp_dir()?;
    let home = temp_dir()?;
    let root = project.path().join(".ardent");
    create_project(project.path(), &["markdown", "rust"])?;
    let user = home.path().join("ardent");
    fs::create_dir_all(user.join("plugins/comments"))?;
    fs::write(
        user.join("plugins/comments/plugin.yaml"),
        "schema: 1\nname: comments\nversion: '1'\nkind: view\ncomponent: view.wasm\n",
    )?;
    fs::write(user.join("plugins/comments/view.wasm"), [])?;
    fs::rename(
        release.path().join("plugins/markdown"),
        user.join("plugins/markdown"),
    )?;
    let before = (snapshot(&user)?, snapshot(&root.join("plugins"))?);
    let config_path = root.join("config.yaml");
    fs::write(
        &config_path,
        "# retain settings\nschema: 1\nformats: {absent: {files: ['old']}, markdown: {files: ['docs/*.md']}, rust: {}}\nviews: {notes: {}}\ntheme: 'night' # keep this spelling\n",
    )?;
    fs::set_permissions(&config_path, fs::Permissions::from_mode(0o600))?;
    let open = |keys: &[u8]| {
        interact_with_home(
            project.path(),
            24,
            home.path(),
            release.executable(),
            |term, _| term.write_all(keys),
        )
    };
    let initial = fs::read(&config_path)?;
    for keys in [b"q".as_slice(), b"\r"] {
        let (status, output) = open(keys)?;
        assert_eq!(status.success(), keys == b"\r", "{output}");
        assert_eq!(fs::read(&config_path)?, initial);
    }
    // absent (missing), comments, markdown, notes (missing), rust
    let (status, output) = open(b" j jjj \r")?;
    assert!(status.success(), "{output}");
    assert!(
        output.contains("absent") && output.contains("missing") && output.contains("[ ] comments"),
        "{output}"
    );
    assert_eq!(
        output
            .lines()
            .take_while(|line| !line.contains("rust"))
            .filter(|line| line.contains("markdown"))
            .count(),
        1
    );
    let edited = fs::read_to_string(&config_path)?;
    assert!(
        edited.starts_with("# retain settings\nschema: 1\n"),
        "{edited}"
    );
    assert!(
        edited.contains("theme: 'night' # keep this spelling"),
        "{edited}"
    );
    assert!(
        edited.contains("markdown: {files: ['docs/*.md']}"),
        "{edited}"
    );
    let config = Config::from_yaml(&edited)?;
    assert_eq!(
        config.formats.keys().collect::<Vec<_>>(),
        ["absent", "markdown"]
    );
    assert_eq!(
        config.formats["absent"].files.as_deref(),
        Some(["old".into()].as_slice())
    );
    assert_eq!(
        config.formats["markdown"].files.as_deref(),
        Some(["docs/*.md".into()].as_slice())
    );
    assert_eq!(
        config.views.keys().collect::<Vec<_>>(),
        ["comments", "notes"]
    );
    assert_eq!(
        fs::metadata(&config_path)?.permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(config.theme.as_deref(), Some("night"));
    assert_eq!(config.exclude, None);
    assert_eq!(before, (snapshot(&user)?, snapshot(&root.join("plugins"))?));
    Ok(())
}

#[test]
fn repeat_init_preserves_a_format_shadowed_by_an_unusable_project_copy()
-> Result<(), Box<dyn std::error::Error>> {
    let release = stage_release()?;
    let home = temp_dir()?;
    let user = home.path().join("ardent");
    fs::create_dir(&user)?;
    fs::rename(release.path().join("plugins"), user.join("plugins"))?;
    for manifest in [
        "bad yaml",
        "schema: 1\nkind: view\nname: markdown\nversion: '1'\ncomponent: view.wasm\n",
    ] {
        let project = temp_dir()?;
        create_project(project.path(), &[])?;
        let root = project.path().join(".ardent");
        let pin = root.join("plugins/markdown");
        fs::create_dir_all(&pin)?;
        fs::write(pin.join("plugin.yaml"), manifest)?;
        fs::write(pin.join("view.wasm"), [])?;
        let path = root.join("config.yaml");
        let original = "schema: 1\nformats: {markdown: {files: ['docs/*.md']}}\n";
        fs::write(&path, original)?;
        let (status, output) = interact_with_home(
            project.path(),
            24,
            home.path(),
            release.executable(),
            |term, _| term.write_all(b"j jj \r"),
        )?;
        assert!(status.success(), "{output}");
        assert!(output.contains("[x] markdown missing"), "{output}");
        assert!(output.contains("[ ] rust"), "{output}");
        let expected = Config::from_yaml(
            "schema: 1\nformats: {markdown: {files: ['docs/*.md']}, rust: {}}\n",
        )?;
        assert_eq!(Config::from_yaml(&fs::read_to_string(path)?)?, expected);
    }
    Ok(())
}

#[test]
fn repeat_init_preserves_views_that_merge_the_previous_format_selection()
-> Result<(), Box<dyn std::error::Error>> {
    let project = temp_dir()?;
    create_project(project.path(), &["markdown"])?;
    let path = project.path().join(".ardent/config.yaml");
    let original = "schema: 1\nformats: &base {rust: {}}\nviews: {<<: [*base]}\n";
    fs::write(&path, original)?;
    let (status, output) = interact(project.path(), 24, |term, _| term.write_all(b" \r"))?;
    assert!(status.success(), "{output}");
    let expected =
        Config::from_yaml("schema: 1\nformats: {rust: {}, markdown: {}}\nviews: {rust: {}}\n")?;
    assert_eq!(Config::from_yaml(&fs::read_to_string(path)?)?, expected);
    Ok(())
}

#[test]
fn repeat_init_disables_a_format_supplied_by_a_merge() -> Result<(), Box<dyn std::error::Error>> {
    let project = temp_dir()?;
    create_project(project.path(), &["markdown", "rust"])?;
    let path = project.path().join(".ardent/config.yaml");
    let merged = "schema: 1\nformats:\n  <<: [{markdown: {}, rust: {files: ['src/*.rs']}}]\n";
    let expected = Config::from_yaml("schema: 1\nformats: {rust: {files: ['src/*.rs']}}\n")?;
    for overrides in ["", "  markdown: {files: ['docs/*.md']}\n"] {
        let original = format!("{merged}{overrides}");
        fs::write(&path, original)?;
        let (status, output) = interact(project.path(), 24, |term, _| term.write_all(b" \r"))?;
        assert!(status.success(), "{output}");
        assert_eq!(Config::from_yaml(&fs::read_to_string(&path)?)?, expected);
    }
    Ok(())
}

#[test]
fn refuses_to_overwrite_a_changed_configuration() -> io::Result<()> {
    let project = temp_dir()?;
    create_project(project.path(), &["markdown"])?;
    let path = project.path().join(".ardent/config.yaml");
    let edit = "schema: 1\ntheme: night\n";
    let (status, output) = interact(project.path(), 24, |term, _| {
        fs::write(&path, edit)?;
        term.write_all(b" \r")
    })?;
    assert!(
        !status.success() && output.contains("changed during plugin selection"),
        "{output}"
    );
    assert_eq!(fs::read_to_string(path)?, edit);
    Ok(())
}

#[test]
fn repeat_init_refuses_a_replaced_project_with_identical_configuration() -> io::Result<()> {
    let project = temp_dir()?;
    create_project(project.path(), &["markdown"])?;
    let root = project.path().join(".ardent");
    let original = snapshot(&root)?;
    let (status, output) = interact(project.path(), 24, |term, _| {
        fs::rename(&root, project.path().join("previous"))?;
        create_project(project.path(), &["markdown"])?;
        term.write_all(b" \r")
    })?;
    assert!(
        !status.success() && output.contains("changed during plugin selection"),
        "{output}"
    );
    assert_eq!(snapshot(&root)?, original);
    Ok(())
}

#[test]
fn invalid_existing_configuration_is_preserved() -> io::Result<()> {
    let project = temp_dir()?;
    create_project(project.path(), &[])?;
    for (contents, message) in [
        ("schema: 12\n", "schema 12"),
        ("schema: 1\nexclude: ['[z-a]']\n", "invalid pattern"),
    ] {
        fs::write(project.path().join(".ardent/config.yaml"), contents)?;
        let before = snapshot(project.path())?;
        let (status, output) = interact(project.path(), 24, |term, _| term.write_all(b"\r"))?;
        assert!(
            !status.success() && output.contains("config.yaml") && output.contains(message),
            "{output}"
        );
        assert_eq!(snapshot(project.path())?, before);
    }
    Ok(())
}

#[test]
fn split_arrow_sequences_select_the_same_row() -> io::Result<()> {
    let release = stage_release()?;
    let home = temp_dir()?;
    let user = home.path().join("ardent");
    fs::create_dir(&user)?;
    fs::rename(release.path().join("plugins"), user.join("plugins"))?;
    for prefix in [b'[', b'O'] {
        let project = temp_dir()?;
        let (status, output) = interact_with_home(
            project.path(),
            24,
            home.path(),
            release.executable(),
            |term, _| {
                resize_to(term, 2, 14)?;
                term.write_all(b"jj\x1b")?;
                thread::sleep(Duration::from_millis(100));
                term.write_all(&[prefix])?;
                thread::sleep(Duration::from_millis(100));
                term.write_all(b"B \r")
            },
        )?;
        assert!(status.success(), "{output}");
        assert!(
            fs::read_to_string(project.path().join(".ardent/config.yaml"))?.contains("rust: {}")
        );
    }
    Ok(())
}

#[test]
fn fresh_init_starts_unchecked_and_uses_selected_user_packages_with_dependencies()
-> Result<(), Box<dyn std::error::Error>> {
    let release = stage_release()?;
    let home = temp_dir()?;
    let project = temp_dir()?;
    let user = home.path().join("ardent");
    fs::create_dir(&user)?;
    fs::rename(release.path().join("plugins"), user.join("plugins"))?;
    let open = |keys: &[u8]| {
        interact_with_home(
            project.path(),
            24,
            home.path(),
            release.executable(),
            |term, _| term.write_all(keys),
        )
    };
    let path = project.path().join(".ardent/config.yaml");
    let config = || Config::from_yaml(&fs::read_to_string(&path).expect("saved config"));
    let (status, output) = open(b"jj \r")?;
    assert!(status.success(), "{output}");
    assert!(config()?.views.contains_key("markdown-task"));
    assert!(config()?.formats.is_empty() && config()?.value_plugins.is_empty());
    let before = fs::read(&path)?;
    let sync = || {
        crate::common::ardent_command(release.executable())
            .arg("sync")
            .env("XDG_CONFIG_HOME", home.path())
            .current_dir(project.path())
            .output()
    };
    fs::write(project.path().join("notes.md"), "- [ ] Write\n")?;
    let result = sync()?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let pin = project.path().join(".ardent/plugins/datetime");
    fs::create_dir_all(&pin)?;
    fs::write(
        pin.join("plugin.yaml"),
        "schema: 1\nname: datetime\nversion: '1'\nkind: view\ncomponent: view.wasm\n",
    )?;
    let failed = sync()?;
    let error = String::from_utf8_lossy(&failed.stderr);
    assert!(
        !failed.status.success()
            && error.contains("markdown-task -> datetime")
            && error.contains("expected value, found view"),
        "{error}"
    );
    fs::rename(pin, project.path().join("broken-copy"))?;
    assert!(sync()?.status.success());
    let provider = user.join("plugins/datetime");
    fs::rename(&provider, home.path().join("saved"))?;
    fs::write(
        &path,
        "schema: 1\nviews: {markdown-task: {}}\nvalue_plugins: {datetime: {}}\n",
    )?;
    let (_, output) = open(b"q")?;
    assert!(output.contains("[x] datetime missing"), "{output}");
    fs::rename(home.path().join("saved"), &provider)?;
    fs::write(&path, &before)?;
    let (_, output) = open(b"q")?;
    for name in ["markdown", "datetime"] {
        assert!(
            output.contains(&format!("[x] {name} (required by markdown-task)")),
            "{output}"
        );
    }
    assert_eq!(fs::read(&path)?, before);
    let (status, output) = open(b" jj \r")?;
    assert!(status.success(), "{output}");
    assert!(config()?.views.is_empty() && config()?.formats.is_empty());
    assert!(config()?.value_plugins.contains_key("datetime"));
    Ok(())
}

#[test]
fn repeat_init_rechecks_packages_after_waiting_for_the_project_lock() -> io::Result<()> {
    let project = temp_dir()?;
    create_project(project.path(), &["markdown", "markdown-task"])?;
    let dir = project.path().join(".ardent");
    let config = dir.join("config.yaml");
    let original = "schema: 1\nformats: {}\nviews: {}\n";
    fs::write(&config, original)?;
    fs::create_dir_all(dir.join("cache"))?;
    let lock = File::create(dir.join(LOCK_FILE))?;
    let (status, output) = interact(project.path(), 24, |term, _| {
        lock.lock()?;
        term.write_all(b"jj \r")?;
        thread::sleep(Duration::from_millis(150));
        fs::rename(dir.join("plugins/datetime"), project.path().join("removed"))?;
        lock.unlock()
    })?;
    assert!(
        !status.success() && output.contains("installed plugins changed"),
        "{output}"
    );
    assert_eq!(fs::read_to_string(config)?, original);
    Ok(())
}
