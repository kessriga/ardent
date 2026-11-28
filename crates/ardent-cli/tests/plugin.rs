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
