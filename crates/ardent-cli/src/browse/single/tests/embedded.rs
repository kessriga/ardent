use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::Command;

use ardent_tui::{BrowserTheme, BrowserUpdate, FileList};
use vt100::Parser;

use super::{Session, open, rust};

#[path = "../../../../tests/common/pty.rs"]
mod pty;
#[path = "../../../../tests/common/terminal_screen.rs"]
mod terminal_screen;

const ORIGINAL: &str = "fn target() {}\nfn untouched() {}\n";
const SAVED: &str = "fn targetxy() {}\nfn untouched() {}\n";
const PALETTE_MESSAGE: &str = "Embedded palette update";

#[test]
#[ignore = "launched by the embedded browser test in a dedicated terminal"]
fn parent_view() -> io::Result<()> {
    let plugin = rust()?;
    let mut child = Some(open(Path::new("child.rs"), plugin.clone(), |candidate| {
        if candidate == b"fn targetx() {}\nfn untouched() {}\n" {
            return Err(io::Error::other("Name rejected by caller"));
        }
        assert_eq!(candidate, SAVED.as_bytes());
        Ok(())
    })?);
    let mut palette = Some(BrowserTheme {
        diagnostic: Some(PALETTE_MESSAGE.into()),
        ..Default::default()
    });
    let parent = FileList {
        files: vec![("parent.rs".into(), None)],
        ..Default::default()
    };
    ardent_tui::run(
        parent,
        BrowserTheme::default(),
        |path| Session::start(Path::new(path), plugin.clone()).map(|(_, document)| document),
        |_| {
            if Path::new("open-child").exists()
                && let Some(file) = child.take()
            {
                return Ok(Some(BrowserUpdate::OpenSingleFile(Box::new(file))));
            }
            if Path::new("update-palette").exists() {
                return Ok(palette.take().map(BrowserUpdate::Theme));
            }
            Ok(None)
        },
    )
}

#[test]
fn edit_real_file_from_running_browser() -> io::Result<()> {
    let workspace = tempfile::tempdir()?;
    let parent = workspace.path().join("parent.rs");
    let child = workspace.path().join("child.rs");
    fs::write(&parent, "fn caller() {}\n")?;
    fs::write(&child, ORIGINAL)?;
    // A standalone run may start with an empty compiled-component cache.
    drop(rust()?);
    let (mut master, slave) = pty::open_terminal(24)?;
    let test_binary = std::env::current_exe()?;
    let test_name = format!(
        "{}::parent_view",
        module_path!().split_once("::").expect("test module").1
    );
    let mut process = pty::detached(Command::new("python3"), test_binary)
        .args(["--exact", &test_name, "--ignored", "--nocapture"])
        .current_dir(workspace.path())
        .stdin(slave.try_clone()?)
        .stdout(slave.try_clone()?)
        .stderr(slave.try_clone()?)
        .spawn()?;
    let mut screen = Parser::default();
    let interaction = (|| -> io::Result<()> {
        let mut wait = |master: &mut fs::File, present: &[&str], absent: &[&str]| {
            terminal_screen::wait_until(
                master,
                &mut screen,
                &format!("show {present:?}"),
                |screen| {
                    let frame = screen.contents();
                    present.iter().all(|text| frame.contains(text))
                        && absent.iter().all(|text| !frame.contains(text))
                },
            )
            .map(|_| ())
        };
        wait(&mut master, &["Explorer", "parent.rs"], &[])?;
        master.write_all(b"\rjp")?;
        wait(&mut master, &["fn caller properties"], &[])?;
        fs::write(workspace.path().join("open-child"), "")?;
        wait(&mut master, &["Outline", "fn target"], &["Explorer"])?;
        master.write_all(b"?")?;
        wait(&mut master, &["Esc close file", "q quit"], &[])?;
        fs::write(workspace.path().join("update-palette"), "")?;
        wait(&mut master, &[PALETTE_MESSAGE], &["Explorer"])?;
        master.write_all(b"jp")?;
        wait(&mut master, &["fn target properties"], &[])?;
        master.write_all(b"qe")?;
        wait(&mut master, &["Editing"], &[])?;
        master.write_all(b"x\r")?;
        wait(&mut master, &["Name rejected by caller"], &[])?;
        assert_eq!(fs::read_to_string(&child)?, ORIGINAL);
        master.write_all(b"y\r")?;
        wait(&mut master, &["fn targetxy"], &["Editing", "Saving"])?;
        assert_eq!(fs::read_to_string(&child)?, SAVED);
        master.write_all(b"p")?;
        wait(&mut master, &["fn targetxy properties"], &[])?;
        master.write_all(b"q\x1b")?;
        wait(&mut master, &["fn caller properties", PALETTE_MESSAGE], &[])?;
        master.write_all(b"q")?;
        wait(&mut master, &["fn caller", "q quit"], &["Esc close file"])?;
        master.write_all(b"q")?;
        terminal_screen::wait_until(&mut master, &mut screen, "restore the terminal", |s| {
            !s.alternate_screen()
        })?;
        Ok(())
    })();
    if interaction.is_err() {
        let _ = process.kill();
    }
    let status = process.wait()?;
    interaction?;
    assert!(status.success());
    assert_eq!(fs::read_to_string(parent)?, "fn caller() {}\n");
    assert!(!workspace.path().join(".ardent").exists());
    Ok(())
}
