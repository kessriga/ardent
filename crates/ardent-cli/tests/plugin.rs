mod common;
#[path = "common/release.rs"]
mod release;

use std::fs;
use std::io;
use std::path::Path;
use std::process::Output;

use crate::release::stage_release;
use common::{ardent_command, create_project, snapshot, temp_dir};

fn run(binary: &Path, cwd: &Path, user: &Path, args: &[&str]) -> io::Result<Output> {
    ardent_command(binary)
        .env("XDG_CONFIG_HOME", user)
        .current_dir(cwd)
        .args(args)
        .output()
}

fn success(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn two_releases_refresh_the_same_user_under_one_lock() -> io::Result<()> {
    use std::fs::{File, TryLockError};
    use std::process::Stdio;
    use std::thread;
    use std::time::{Duration, Instant};

    let first = stage_release()?;
    let second = stage_release()?;
    let user = temp_dir()?;
    let installed = user.path().join("ardent");
    fs::create_dir(&installed)?;
    let user_lock = File::create(installed.join("plugins.lock"))?;
    for (release, id) in [(&first, "first"), (&second, "second")] {
        for name in ["datetime", "markdown", "markdown-task", "rust", "yaml"] {
            fs::write(
                release.path().join("plugins").join(name).join("release-id"),
                id,
            )?;
        }
    }
    let start = |release: &release::Release| {
        ardent_command(release.executable())
            .env("XDG_CONFIG_HOME", user.path())
            .args(["plugin", "refresh-bundled"])
            .stderr(Stdio::piped())
            .spawn()
    };
    // Pause the first batch at its release read, after it takes the user lock.
    let publishing = File::create(first.path().join(".ardent-release.lock"))?;
    publishing.lock()?;
    let mut first_child = start(&first)?;
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        match user_lock.try_lock() {
            Err(TryLockError::WouldBlock) => break,
            Err(TryLockError::Error(error)) => return Err(error),
            Ok(()) => user_lock.unlock()?,
        }
        assert!(
            first_child.try_wait()?.is_none() && Instant::now() < deadline,
            "first refresh never took the user lock"
        );
        thread::sleep(Duration::from_millis(10));
    }
    let second_child = start(&second)?;
    drop(publishing);
    success(first_child.wait_with_output()?);
    success(second_child.wait_with_output()?);
    for name in ["datetime", "markdown", "markdown-task", "rust", "yaml"] {
        assert_eq!(
            fs::read_to_string(installed.join("plugins").join(name).join("release-id"))?,
            "second"
        );
    }
    Ok(())
}

#[test]
fn refresh_bundled_replaces_older_declarations_but_checks_package_identity() -> io::Result<()> {
    let release = stage_release()?;
    let user = temp_dir()?;
    let plugins = user.path().join("ardent/plugins");
    let bundled = release.path().join("plugins");
    let refresh = || {
        run(
            release.executable(),
            user.path(),
            user.path(),
            &["plugin", "refresh-bundled"],
        )
    };
    success(refresh()?);
    for (name, current, old) in [
        (
            "markdown-task",
            r#""type": "datetime.DateTime""#,
            r#""value-type": "datetime.DateTime""#,
        ),
        ("rust", r#""base": "lsp.rename""#, r#""type": "lsp.rename""#),
    ] {
        let path = plugins.join(name).join("plugin.yaml");
        let manifest = fs::read_to_string(&path)?;
        assert!(manifest.contains(current));
        fs::write(path, manifest.replace(current, old))?;
    }
    let installed = plugins.join("markdown-task");
    let original = snapshot(&installed)?;
    let replacement = bundled.join("markdown-task/plugin.yaml");
    let manifest = fs::read_to_string(&replacement)?;
    fs::write(&replacement, "invalid")?;
    assert!(!refresh()?.status.success());
    assert_eq!(snapshot(&installed)?, original);
    fs::write(&replacement, &manifest)?;
    success(refresh()?);
    assert_eq!(snapshot(&plugins)?, snapshot(&bundled)?);

    let path = installed.join("plugin.yaml");
    for wrong in [
        manifest.replace("kind: view", "kind: format"),
        manifest.replace("name: \"markdown-task\"", "name: other"),
        manifest.replace("schema: 1", "schema: 2"),
    ] {
        assert_ne!(wrong, manifest);
        fs::write(&path, &wrong)?;
        assert!(!refresh()?.status.success());
        assert_eq!(fs::read_to_string(&path)?, wrong);
    }
    Ok(())
}

#[test]
fn update_refreshes_a_view_package_and_preserves_stored_entries() -> io::Result<()> {
    let release = stage_release()?;
    let project = temp_dir()?;
    let root = project.path();
    let home = temp_dir()?;
    create_project(root, &["markdown"])?;
    let cmd = |args: &[&str]| run(release.executable(), root, home.path(), args);
    success(cmd(&["plugin", "install", "markdown-task", "--project"])?);
    let config = root.join(".ardent/config.yaml");
    let config_bytes = fs::read(&config)?;
    let view = root.join(".ardent/views/notes.md");
    fs::create_dir_all(&view)?;
    let stored = view.join("markdown-task.yaml");
    let entry = include_bytes!("../../../examples/.ardent/views/notes.md/markdown-task.yaml");
    fs::write(&stored, entry)?;
    let package = root.join(".ardent/plugins/markdown-task");
    fs::write(package.join("view.wasm"), b"old component")?;
    let old = snapshot(&package)?;
    let dependency = release.path().join("plugins/datetime/value.wasm");
    let bytes = fs::read(&dependency)?;
    fs::write(&dependency, b"invalid")?;
    let failed = cmd(&["update"])?;
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("datetime"));
    assert_eq!(snapshot(&package)?, old);
    fs::write(&dependency, bytes)?;
    assert!(success(cmd(&["update"])?).contains("markdown-task"));
    assert!(root.join(".ardent/plugins/datetime/value.wasm").is_file());
    assert_eq!(
        snapshot(&package)?,
        snapshot(&release.path().join("plugins/markdown-task"))?
    );
    assert_eq!(fs::read(stored)?, entry);
    assert_eq!(fs::read(config)?, config_bytes);
    Ok(())
}

#[test]
fn manages_copies_independently_and_refreshes_equal_versions() -> io::Result<()> {
    let release = stage_release()?;
    let temp = temp_dir()?;
    let root = temp.path().join("project");
    let user = temp.path().join("user");
    fs::create_dir(&root)?;
    create_project(&root, &["markdown"])?;
    let binary = release.executable();
    let user_package = user.join("ardent/plugins/markdown");
    let pin = root.join(".ardent/plugins/markdown");
    let config = root.join(".ardent/config.yaml");
    let config_bytes = fs::read(&config)?;
    let outside = |args: &[&str]| run(binary, temp.path(), &user, args);
    let inside = |args: &[&str]| run(binary, &root, &user, args);
    success(outside(&["plugin", "install", "markdown"])?);
    let version = "markdown\t0.1.0";
    assert_eq!(
        success(outside(&["plugin", "ls"])?),
        format!("{version}\tuser\n")
    );
    assert_eq!(
        success(inside(&["plugin", "ls"])?),
        format!("{version}\tuser\n{version}\tproject\n")
    );
    assert!(
        !outside(&["plugin", "install", "rust", "--project"])?
            .status
            .success()
    );
    let other = user.join("ardent/plugins/custom");
    fs::create_dir(&other)?;
    fs::write(
        other.join("plugin.yaml"),
        "schema: 1\nkind: view\nname: custom\nversion: '1'\ncomponent: custom.wasm\n",
    )?;
    fs::write(other.join("custom.wasm"), "local view")?;
    fs::write(user_package.join("format.wasm"), "old component")?;
    fs::write(user_package.join("obsolete"), "old")?;
    success(inside(&["plugin", "install", "markdown"])?);
    assert_eq!(snapshot(&user_package)?, snapshot(&pin)?);
    success(inside(&["plugin", "remove", "markdown", "--project"])?);
    assert!(!pin.try_exists()?);
    fs::write(root.join("README.md"), "# Hello\n")?;
    success(inside(&["sync"])?);
    assert!(
        root.join(".ardent/cache/files/README.md/structure.yaml")
            .is_file()
    );
    success(inside(&["plugin", "install", "markdown", "--project"])?);
    success(inside(&["plugin", "remove", "markdown"])?);
    assert!(pin.is_dir());
    assert!(!user_package.try_exists()?);
    assert_eq!(fs::read(other.join("custom.wasm"))?, b"local view");
    assert_eq!(fs::read(config)?, config_bytes);
    Ok(())
}

#[test]
fn failed_refresh_preserves_the_previous_user_package_and_rejects_invalid_removal() -> io::Result<()>
{
    let release = stage_release()?;
    let temp = temp_dir()?;
    let user = temp.path().join("xdg");
    let cmd = |args: &[&str]| run(release.executable(), temp.path(), &user, args);
    success(cmd(&["plugin", "install", "markdown"])?);
    let installed = user.join("ardent/plugins/markdown");
    let original = snapshot(&installed)?;
    fs::write(
        release.path().join("plugins/markdown/format.wasm"),
        "invalid",
    )?;
    assert!(!cmd(&["plugin", "install", "markdown"])?.status.success());
    assert!(!cmd(&["plugin", "remove", "../markdown"])?.status.success());
    assert_eq!(snapshot(&installed)?, original);
    Ok(())
}

#[test]
fn sync_recovers_an_interrupted_user_refresh() -> io::Result<()> {
    let release = stage_release()?;
    let temp = temp_dir()?;
    let root = temp.path().join("project");
    let user = temp.path().join("user");
    fs::create_dir(&root)?;
    create_project(&root, &[])?;
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nformats: {markdown: {}}\n",
    )?;
    let cmd = |args: &[&str]| run(release.executable(), &root, &user, args);
    success(cmd(&["plugin", "install", "markdown"])?);
    let plugins = user.join("ardent/plugins");
    let marker = plugins.join(".ardent-update-markdown/ardent-plugin-update-v1");
    fs::create_dir_all(&marker)?;
    fs::rename(plugins.join("markdown"), marker.join("previous"))?;
    fs::write(root.join("README.md"), "# Restored\n")?;
    success(cmd(&["sync"])?);
    assert!(plugins.join("markdown/format.wasm").is_file());
    assert!(
        root.join(".ardent/cache/files/README.md/structure.yaml")
            .is_file()
    );
    assert!(!marker.try_exists()?);
    Ok(())
}

#[test]
fn same_name_view_survives_install_and_only_the_named_copy_is_removed() -> io::Result<()> {
    let release = stage_release()?;
    let temp = temp_dir()?;
    let user = temp.path().join("xdg");
    let root = user.join("ardent/plugins");
    let occupied = root.join("markdown");
    fs::create_dir_all(&occupied)?;
    fs::write(
        occupied.join("plugin.yaml"),
        "schema: 1\nname: markdown\nkind: view\nversion: '3'\ncomponent: view.wasm\n",
    )?;
    fs::write(occupied.join("view.wasm"), "private")?;
    let original = snapshot(&occupied)?;
    let cmd = |args: &[&str]| run(release.executable(), temp.path(), &user, args);
    assert!(!cmd(&["plugin", "install", "markdown"])?.status.success());
    assert_eq!(snapshot(&occupied)?, original);
    let broken = root.join("custom");
    fs::create_dir(&broken)?;
    fs::write(broken.join("plugin.yaml"), "unreadable manifest")?;
    success(cmd(&["plugin", "remove", "markdown"])?);
    assert!(!occupied.try_exists()?);
    assert_eq!(
        fs::read(broken.join("plugin.yaml"))?,
        b"unreadable manifest"
    );
    Ok(())
}

#[test]
fn inventory_reports_a_bad_package_and_lists_healthy_copies_in_both_scopes() -> io::Result<()> {
    let root = temp_dir()?;
    let user = root.path().join("xdg");
    create_project(root.path(), &["rust"])?;
    let plugins = user.join("ardent/plugins");
    fs::create_dir_all(plugins.join("broken"))?;
    fs::write(plugins.join("broken/plugin.yaml"), "bad yaml")?;
    let view = plugins.join("comments");
    fs::create_dir(&view)?;
    fs::write(
        view.join("plugin.yaml"),
        "schema: 1\nkind: view\nname: comments\nversion: '1'\ncomponent: view.wasm\n",
    )?;
    let output = run(
        Path::new(env!("CARGO_BIN_EXE_ardent")),
        root.path(),
        &user,
        &["plugin", "ls"],
    )?;
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains(&plugins.join("broken/plugin.yaml").display().to_string())
    );
    assert_eq!(success(output), "comments\t1\tuser\nrust\t0.1.0\tproject\n");
    Ok(())
}

#[cfg(unix)]
#[test]
fn private_install_staging_does_not_block_other_project_members() -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let project = temp_dir()?;
    create_project(project.path(), &["markdown"])?;
    let plugins = project.path().join(".ardent/plugins");
    let stage = plugins.join(".ardent-A2b8cD");
    fs::create_dir(&stage)?;
    fs::set_permissions(&stage, fs::Permissions::from_mode(0o000))?;
    let check = |args: &[&str]| {
        run(
            Path::new(env!("CARGO_BIN_EXE_ardent")),
            project.path(),
            &project.path().join("xdg"),
            args,
        )
    };
    let ls = check(&["plugin", "ls"])?;
    let sync = check(&["sync"])?;
    fs::set_permissions(&stage, fs::Permissions::from_mode(0o700))?;
    assert!(
        ls.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&ls.stderr)
    );
    assert_eq!(success(ls), "markdown\t0.1.0\tproject\n");
    success(sync);
    let unrelated = stage.join("plugin.yaml");
    fs::write(&unrelated, "bad manifest")?;
    let ls = check(&["plugin", "ls"])?;
    assert!(String::from_utf8_lossy(&ls.stderr).contains(&unrelated.display().to_string()));
    success(ls);
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_new_project_package_inherits_sharing_with_a_private_umask() -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let release = stage_release()?;
    let project = temp_dir()?;
    create_project(project.path(), &[])?;
    let root = project.path().join(".ardent");
    fs::set_permissions(&root, fs::Permissions::from_mode(0o775))?;
    success(
        ardent_command("sh")
            .args([
                "-c",
                "umask 077 && exec \"$1\" plugin install markdown --project",
                "sh",
            ])
            .arg(release.executable())
            .current_dir(project.path())
            .output()?,
    );
    for (relative, mode) in [
        ("plugins", 0o775),
        ("plugins/markdown", 0o775),
        ("plugins/markdown/format.wasm", 0o664),
    ] {
        assert_eq!(
            fs::metadata(root.join(relative))?.permissions().mode() & 0o777,
            mode,
            "{relative}"
        );
    }
    Ok(())
}

#[test]
fn sync_recovers_user_dependencies_before_tracking_files() -> io::Result<()> {
    let release = stage_release()?;
    let project = temp_dir()?;
    let home = temp_dir()?;
    let root = project.path();
    create_project(root, &[])?;
    let cmd = |args: &[&str]| run(release.executable(), root, home.path(), args);
    for name in ["markdown", "datetime", "markdown-task"] {
        success(cmd(&["plugin", "install", name])?);
    }
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nviews: {markdown-task: {}}\n",
    )?;
    fs::write(root.join("notes.md"), "- [ ] Restore\n")?;
    let plugins = home.path().join("ardent/plugins");
    success(cmd(&["sync"])?);
    let structure = root.join(".ardent/cache/files/notes.md/structure.yaml");
    let before = fs::read(&structure)?;
    for name in ["markdown-task", "datetime", "markdown"] {
        let marker = plugins.join(format!(".ardent-update-{name}/ardent-plugin-update-v1"));
        fs::create_dir_all(&marker)?;
        fs::rename(plugins.join(name), marker.join("previous"))?;
        success(cmd(&["sync"])?);
        assert!(plugins.join(name).join("plugin.yaml").is_file());
        assert_eq!(fs::read(&structure)?, before);
    }
    Ok(())
}

#[test]
fn project_refresh_checks_the_entire_graph_before_replacing_a_view() -> io::Result<()> {
    let release = stage_release()?;
    let project = temp_dir()?;
    let home = temp_dir()?;
    let root = project.path();
    create_project(root, &["markdown"])?;
    let cmd = |args: &[&str]| run(release.executable(), root, home.path(), args);
    let refresh = ["plugin", "install", "markdown-task", "--project"];
    success(cmd(&refresh)?);
    let plugins = root.join(".ardent/plugins");
    let view = plugins.join("markdown-task");
    let path = view.join("plugin.yaml");
    let manifest = fs::read_to_string(&path)?;
    fs::write(&path, manifest.replace("  \"datetime\": \"value\"\n", ""))?;
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nviews: {markdown-task: {}}\n",
    )?;
    let old = snapshot(&view)?;
    success(cmd(&["plugin", "install", "datetime"])?);
    let user_manifest = home.path().join("ardent/plugins/datetime/plugin.yaml");
    let provider = fs::read_to_string(&user_manifest)?;
    fs::write(
        &user_manifest,
        format!("{provider}\ndependencies: {{missing: value}}\n"),
    )?;
    for args in [&["update"][..], &refresh] {
        let failed = cmd(args)?;
        let error = String::from_utf8_lossy(&failed.stderr);
        assert!(
            !failed.status.success() && error.contains("markdown-task -> datetime -> missing"),
            "{error}"
        );
        assert_eq!(snapshot(&view)?, old);
    }
    success(cmd(&["plugin", "remove", "datetime"])?);
    success(cmd(&refresh)?);
    assert!(plugins.join("datetime/value.wasm").is_file());
    assert_eq!(fs::read_to_string(path)?, manifest);

    let marker = plugins.join(".ardent-update-datetime/ardent-plugin-update-v1");
    fs::create_dir_all(&marker)?;
    fs::write(plugins.join("datetime/local"), "preserve")?;
    fs::rename(plugins.join("datetime"), marker.join("previous"))?;
    fs::write(view.join("old"), "refresh")?;
    success(cmd(&refresh)?);
    assert!(!marker.exists());
    assert!(!view.join("old").exists());
    assert_eq!(
        fs::read_to_string(plugins.join("datetime/local"))?,
        "preserve"
    );
    success(cmd(&["sync"])?);
    Ok(())
}
