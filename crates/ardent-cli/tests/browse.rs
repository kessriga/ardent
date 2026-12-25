#![cfg(any(target_os = "linux", target_os = "macos"))]

mod common;
#[path = "common/terminal.rs"]
mod pty;
#[path = "common/release.rs"]
mod release;
#[path = "browse/rust_lsp.rs"]
mod rust_lsp;
#[path = "common/terminal_screen.rs"]
mod terminal_screen;

use rustix::process::{self, Pid, Signal};
use std::fs::{self, File};
use std::io::{self, Write};
use std::num::NonZeroU16;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Child, Command};
use std::sync::LazyLock;
use std::thread;
use std::time::{Duration, Instant};

use rustix::termios;
use vt100::{Parser, Screen};

// Keep cold component compilation outside the deadlines for terminal interaction.
static BROWSER_CACHE: LazyLock<io::Result<()>> = LazyLock::new(|| {
    let cache = common::test_home().join("cache/ardent/compiled/shared");
    ardent_format::CelEngine::new(Some(&cache)).map_err(io::Error::other)?;
    let project = common::temp_dir()?;
    let release = release::stage_release()?;
    common::create_project(project.path(), &["markdown", "rust"])?;
    let output = common::ardent_command(release.executable())
        .arg("sync")
        .current_dir(project.path())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    Ok(())
});

struct Session {
    child: Child,
    master: File,
    terminal: Parser,
}

impl Session {
    fn open(dir: &Path, slave: &File, master: File) -> io::Result<Self> {
        Self::open_command(
            pty::ardent_command(env!("CARGO_BIN_EXE_ardent")),
            dir,
            slave,
            master,
        )
    }

    fn open_command(
        mut command: Command,
        dir: &Path,
        slave: &File,
        master: File,
    ) -> io::Result<Self> {
        BROWSER_CACHE.as_ref().map_err(io::Error::other)?;
        let mut terminal = Parser::default();
        set_terminal_size(&mut terminal, slave)?;
        Ok(Self {
            child: command
                .current_dir(dir)
                .env_remove("NO_COLOR")
                .stdin(slave.try_clone()?)
                .stdout(slave.try_clone()?)
                .stderr(slave.try_clone()?)
                .spawn()?,
            master,
            terminal,
        })
    }

    fn signal(&self, signal: Signal) -> io::Result<()> {
        let pid = Pid::from_child(&self.child);
        Ok(process::kill_process(pid, signal)?)
    }
    fn keys(&mut self, keys: &[u8]) -> io::Result<()> {
        self.master.write_all(keys)
    }

    fn resize(&mut self, slave: &File, rows: u16, columns: u16) -> io::Result<()> {
        pty::resize_to(slave, rows, columns)?;
        set_terminal_size(&mut self.terminal, slave)?;
        self.signal(Signal::WINCH)
    }

    fn wait_for(&mut self, text: &str) -> io::Result<String> {
        self.wait_screen(&[text], &[])
    }

    fn wait_screen(&mut self, present: &[&str], absent: &[&str]) -> io::Result<String> {
        self.wait_until(&format!("show {present:?}, hide {absent:?}"), |screen| {
            let text = screen.contents();
            present.iter().all(|s| text.contains(s)) && absent.iter().all(|s| !text.contains(s))
        })
    }

    fn wait_saved_deadline(&mut self, stored: &Path, date: &str) -> io::Result<()> {
        self.wait_until(&format!("save deadline {date}"), |_| {
            fs::read_to_string(stored).is_ok_and(|yaml| yaml.contains(date))
        })?;
        self.wait_screen(
            &[&format!("deadline: {date}")],
            &["Editing", "NORMAL", "INSERT", "Saving…"],
        )?;
        Ok(())
    }

    fn wait_selected_property(&mut self, field: &str) -> io::Result<String> {
        self.wait_until(&format!("select {field}"), |screen| {
            selected_property_row(&screen.contents()).is_some_and(|row| row.starts_with(field))
        })
    }

    fn select_lower_property_row(&mut self, selected: &str, target: &str) -> io::Result<()> {
        let selected = selected.strip_prefix("> ").unwrap_or(selected);
        let mut view = self.wait_selected_property(selected)?;
        while let Some(current) = selected_property_row(&view) {
            if current.starts_with(target) {
                return Ok(());
            }
            self.keys(b"j")?;
            view = self.wait_until(target, |screen| {
                selected_property_row(&screen.contents())
                    .is_some_and(|row| property_row_label(row) != property_row_label(current))
            })?;
        }
        Err(io::Error::other(format!(
            "lost selection while moving to {target}"
        )))
    }

    // Diagnostics can wrap in the middle of a word after the absolute project path.
    fn wait_status_text(&mut self, expected: &str) -> io::Result<String> {
        let compact = |s: &str| s.split_whitespace().collect::<String>();
        let needle = compact(expected);
        self.wait_until(&format!("show {expected:?} below the panes"), |screen| {
            screen
                .contents()
                .rsplit_once('┘')
                .is_some_and(|(_, bar)| compact(bar).contains(&needle))
        })
    }

    fn open_selected_file(&mut self) -> io::Result<()> {
        self.keys(b"\r")?;
        self.wait_focused_pane("Outline")
    }

    fn wait_focused_pane(&mut self, title: &str) -> io::Result<()> {
        let label = format!("┌─{title}");
        self.wait_until(title, |screen| {
            screen
                .rows(0, screen.size().1.get())
                .enumerate()
                .any(|(y, row)| {
                    row.find(&label).is_some_and(|offset| {
                        let x = row[..offset].chars().count() as u16;
                        screen
                            .cell(y as u16, x)
                            .is_some_and(|cell| cell.fgcolor() != vt100::Color::Default)
                    })
                })
        })?;
        Ok(())
    }

    fn wait_source_color(
        &mut self,
        line: &str,
        column: u16,
        color: vt100::Color,
    ) -> io::Result<()> {
        self.wait_until(line, |screen| {
            screen
                .rows(0, screen.size().1.get())
                .enumerate()
                .any(|(row, text)| {
                    text.strip_prefix('│')
                        .is_some_and(|inside| inside.starts_with(line))
                        && screen
                            .cell(row as u16, column + 1)
                            .is_some_and(|cell| cell.fgcolor() == color)
                })
        })?;
        Ok(())
    }

    fn wait_restored(&mut self) -> io::Result<()> {
        self.wait_until("restore the previous screen and cursor", |screen| {
            !screen.alternate_screen() && !screen.hide_cursor()
        })?;
        Ok(())
    }

    fn wait_until(&mut self, goal: &str, ready: impl Fn(&Screen) -> bool) -> io::Result<String> {
        terminal_screen::wait_until(&mut self.master, &mut self.terminal, goal, ready)
    }
}

// Action discovery can replace a row's marker and value before the terminal handles the next key.
fn property_row_label(row: &str) -> &str {
    let name = row.trim_start_matches(['▸', '▾', '⚬']).trim_start();
    name.split_once(':').map_or(name, |(label, _)| label)
}

fn selected_property_row(view: &str) -> Option<&str> {
    view.lines()
        .flat_map(|line| {
            std::iter::once(line).chain(
                line.match_indices('│')
                    .map(|(index, border)| &line[index + border.len()..]),
            )
        })
        .filter_map(|pane| pane.trim_start().strip_prefix("> "))
        .map(|row| {
            // A vertical bar belongs to the guides only when an arm follows it.
            let branch = row.trim_start_matches([' ', '│']);
            let row = branch
                .strip_prefix("├─")
                .or_else(|| branch.strip_prefix("└─"))
                .unwrap_or_else(|| row.trim_start());
            row.split_once('│')
                .map_or(row, |(label, _)| label)
                .trim_end()
        })
        .find(|row| row.starts_with(['▸', '▾', '⚬', '┄']))
}

#[test]
fn single_file_property_selection_ignores_cursor_text_in_values() {
    let view = "│  ⚬ note: see > ⚬ wrong: 1 │\n│>  │  ⚬ behind: 1 │\n│   │> │ └─⚬ right: a > b │";
    assert_eq!(selected_property_row(view), Some("⚬ right: a > b"));
    assert_eq!(
        selected_property_row("│ file │ > ├─▸ action │"),
        Some("▸ action")
    );
}

fn set_terminal_size(terminal: &mut Parser, slave: &File) -> io::Result<()> {
    let size = termios::tcgetwinsize(slave)?;
    let rows = NonZeroU16::try_from(size.ws_row).map_err(io::Error::other)?;
    let columns = NonZeroU16::try_from(size.ws_col).map_err(io::Error::other)?;
    terminal.set_size(rows, columns);
    Ok(())
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn single_file_opens_and_edits_outside_and_inside_a_project() -> io::Result<()> {
    let workspace = common::temp_dir()?;
    let user = common::temp_dir()?;
    let user_package = user.path().join("ardent/plugins/rust");
    fs::create_dir_all(&user_package)?;
    let rust = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/rust");
    for file in ["plugin.yaml", "format.wasm"] {
        fs::copy(rust.join(file), user_package.join(file))?;
    }
    let root = workspace.path();
    let path = root.join("ignored.rs");
    for project in [false, true] {
        fs::write(&path, "fn count() {}\n")?;
        if project {
            common::create_project(root, &["rust"])?;
            fs::write(root.join(".gitignore"), "ignored.rs\n")?;
            fs::write(
                root.join(".ardent/plugins/rust/format.wasm"),
                b"broken project pin",
            )?;
        }
        let project_files = project
            .then(|| common::snapshot(&root.join(".ardent")))
            .transpose()?;
        let mut command = pty::ardent_command(env!("CARGO_BIN_EXE_ardent"));
        command
            .env("XDG_CONFIG_HOME", user.path())
            .arg("browse")
            .arg(if project {
                path.as_path()
            } else {
                Path::new("ignored.rs")
            });
        let (master, slave) = pty::open_terminal(32)?;
        let mut session = Session::open_command(command, root, &slave, master)?;
        session.wait_screen(&["Outline", "fn count"], &["Explorer"])?;
        session.keys(b"jp")?;
        session.wait_for("fn count properties")?;
        session.keys(b"qe")?;
        session.wait_for("Editing")?;
        session.keys(&[0x7f; 5])?;
        session.keys(b"total")?;
        if !project {
            let config = user.path().join("ardent/config.yaml");
            fs::write(&config, "schema: 1\ntheme: [\n")?;
            session.wait_screen(&["unclosed bracket", "Editing", "total"], &[])?;
            fs::write(&config, "schema: 1\n")?;
            session.wait_screen(&["Editing", "total"], &["unclosed bracket"])?;
        }
        session.keys(b"\r")?;
        session.wait_screen(&["fn total"], &["Saving", "Editing"])?;
        assert_eq!(fs::read_to_string(&path)?, "fn total() {}\n");
        session.keys(b"q")?;
        session.wait_restored()?;
        assert!(session.child.wait()?.success());
        match project_files {
            Some(before) => assert_eq!(common::snapshot(&root.join(".ardent"))?, before),
            None => assert!(!root.join(".ardent").exists()),
        }
    }
    Ok(())
}

#[test]
fn single_file_uses_the_user_theme_and_refreshes_it_while_reading() -> io::Result<()> {
    use vt100::Color::Rgb;

    let workspace = common::temp_dir()?;
    let user = common::temp_dir()?;
    let config = user.path().join("ardent");
    let package = config.join("plugins/markdown");
    fs::create_dir_all(&package)?;
    let markdown = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/markdown");
    for file in ["plugin.yaml", "format.wasm"] {
        fs::copy(markdown.join(file), package.join(file))?;
    }
    let themes = config.join("themes");
    fs::create_dir(&themes)?;
    let palette = themes.join("daylight.yaml");
    fs::write(config.join("config.yaml"), "schema: 1\ntheme: daylight\n")?;
    fs::write(&palette, "schema: 1\nsource: {heading: '#123456'}\n")?;
    fs::write(workspace.path().join("notes.md"), "# One\n\n# Two\n")?;

    let (master, slave) = pty::open_terminal(24)?;
    let mut command = pty::ardent_command(env!("CARGO_BIN_EXE_ardent"));
    command
        .env("XDG_CONFIG_HOME", user.path())
        .args(["browse", "notes.md"]);
    let mut session = Session::open_command(command, workspace.path(), &slave, master)?;
    session.wait_for("Outline")?;
    session.keys(b"jj")?;
    session.wait_source_color("# Two", 0, Rgb(0x12, 0x34, 0x56))?;
    fs::write(&palette, "schema: 1\nsource: {heading: '#654321'}\n")?;
    session.wait_source_color("# Two", 0, Rgb(0x65, 0x43, 0x21))?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn single_file_argument_can_be_omitted_to_browse_the_project() -> io::Result<()> {
    let root = common::temp_dir()?;
    common::create_project(root.path(), &["markdown"])?;
    fs::write(root.path().join("tracked.md"), "# Tracked\n")?;
    for args in [&[][..], &["browse"][..]] {
        let mut command = pty::ardent_command(env!("CARGO_BIN_EXE_ardent"));
        command.args(args);
        let (master, slave) = pty::open_terminal(24)?;
        let mut session = Session::open_command(command, root.path(), &slave, master)?;
        session.wait_screen(&["Explorer", "tracked.md"], &[])?;
        session.keys(b"q")?;
        session.wait_restored()?;
        assert!(session.child.wait()?.success());
    }
    Ok(())
}

#[test]
fn single_file_reports_missing_and_ambiguous_format_matches() -> io::Result<()> {
    let root = common::temp_dir()?;
    let user = common::temp_dir()?;
    let user_plugins = user.path().join("ardent/plugins");
    let path = root.path().join("example.unknown");
    fs::write(&path, "sample")?;
    for ambiguous in [false, true] {
        if ambiguous {
            for name in ["alpha", "beta"] {
                let dir = user_plugins.join(name);
                fs::create_dir_all(&dir)?;
                fs::write(
                    dir.join("plugin.yaml"),
                    format!(
                        "schema: 1\nkind: format\nname: {name}\nversion: '1'\ncomponent: format.wasm\nfiles: ['*.unknown']\n"
                    ),
                )?;
            }
        }
        let mut command = pty::ardent_command(env!("CARGO_BIN_EXE_ardent"));
        command
            .env("XDG_CONFIG_HOME", user.path())
            .args(["browse", "example.unknown"]);
        let (master, slave) = pty::open_terminal(20)?;
        let mut session = Session::open_command(command, root.path(), &slave, master)?;
        let expected = if ambiguous {
            "multipleuser-installedformatsmatch:alpha,beta"
        } else {
            "nouser-installedformatmatchesthisfile"
        };
        session.wait_until("report the format selection error", |screen| {
            let message: String = screen.contents().split_whitespace().collect();
            message.contains("example.unknown") && message.contains(expected)
        })?;
        assert!(!session.child.wait()?.success());
        assert_eq!(fs::read_to_string(&path)?, "sample");
    }
    Ok(())
}

#[test]
fn typing_a_question_while_opening_a_file_preserves_the_prompt() -> io::Result<()> {
    let dir = common::temp_dir()?;
    common::create_project(dir.path(), &["markdown"])?;
    fs::write(dir.path().join("notes.md"), "# Notes\n")?;
    let (master, slave) = pty::open_terminal(32)?;
    let mut session = Session::open(dir.path(), &slave, master)?;
    session.wait_for("notes.md")?;
    session.keys(b"\rGquestion")?;
    session.wait_screen(&["Ask agent: notes.md", "question"], &[])?;
    Ok(())
}

#[test]
fn packaged_agent_conversation_keeps_follow_ups_and_target_changes() -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let release = release::stage_release()?;
    let project = common::temp_dir()?;
    common::create_project(project.path(), &["markdown", "datetime"])?;
    fs::write(project.path().join("notes.md"), "# Notes\n")?;
    fs::write(
        project.path().join(".ardent/config.yaml"),
        "schema: 1
formats: {markdown: {}}
value_plugins: {datetime: {}}
tag-definitions:
  issue:
    properties: {due: {type: datetime.DateTime, inline: false}}
    fields: {issue.due: '2028-02-28'}
tag-extensions:
  markdown.heading: {tags: [issue]}
",
    )?;
    let codex = release.path().join("codex");
    fs::write(&codex, include_bytes!("common/conversation_agent.py"))?;
    fs::set_permissions(codex, fs::Permissions::from_mode(0o755))?;
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let search = std::env::join_paths(
        std::iter::once(release.path().to_owned()).chain(std::env::split_paths(&paths)),
    )
    .map_err(io::Error::other)?;
    let mut command = pty::ardent_command(release.executable());
    command
        .env("PATH", search)
        .env("XDG_DATA_HOME", release.path().join("data"));
    let (master, slave) = pty::open_terminal(32)?;
    let mut session = Session::open_command(command, project.path(), &slave, master)?;
    session.wait_for("notes.md")?;
    session.open_selected_file()?;
    session.keys(b":Question?\r")?;
    session.wait_screen(
        &[
            "Ask agent: notes.md",
            "You: Question?",
            "Agent: First answer",
        ],
        &[],
    )?;
    session.keys(b"Why: here?\r")?;
    session.wait_for("Agent: Follow-up received")?;
    session.keys(b"\x1b")?;
    session.wait_screen(&[], &["Ask agent: notes.md"])?;
    session.keys(b"j:Next?\r")?;
    session.wait_screen(
        &[
            "Ask agent: notes.md#Notes",
            "You: Next?",
            "Agent: First answer",
            "Agent: Second target received",
        ],
        &[],
    )?;
    session.keys(b"\x1b")?;
    session.wait_screen(&[], &["Ask agent: notes.md#Notes"])?;
    session.keys(b"G")?;
    session.wait_screen(
        &["Ask agent: notes.md#Notes", "Agent: Second target received"],
        &[],
    )?;
    session.keys(b"\x1b")?;
    session.wait_screen(&[], &["Ask agent:"])?;
    session.keys(b"p")?;
    session.select_lower_property_row("▸ base: #markdown.heading", "▸ due:")?;
    session.keys(b":Why due?\r")?;
    session.wait_screen(
        &[
            "Ask agent: notes.md#Notes ⁘issue.due",
            "Agent: Property received",
        ],
        &[],
    )?;
    session.keys(b">create rust.fn --name reset\r")?;
    session.wait_for("Agent: Literal received")?;
    session.keys(b"\x1b")?;
    session.wait_screen(&["> ▸ due: 2028-02-28"], &["Ask agent:"])?;
    Ok(())
}

#[test]
fn outline_shortcuts_move_an_expanded_module_past_one_sibling_per_press() -> io::Result<()> {
    let dir = common::temp_dir()?;
    common::create_project(dir.path(), &["rust"])?;
    let path = dir.path().join("items.rs");
    let module = "mod topic { fn nested() {} }";
    let source = format!("{module}\nstruct Middle;\nstruct Last;\n");
    fs::write(&path, source)?;
    let (master, slave) = pty::open_terminal(32)?;
    let mut session = Session::open(dir.path(), &slave, master)?;
    session.resize(&slave, 32, 110)?;
    session.wait_for("items.rs")?;
    session.open_selected_file()?;
    session.keys(b"jl")?;
    session.wait_for("fn nested")?;

    for (keys, expected, last_label) in [
        (
            b"\x1bj\x1bj".as_slice(),
            format!("struct Middle;\nstruct Last;\n{module}\n"),
            "mod topic",
        ),
        (
            b"\x1bj\x1bk".as_slice(),
            format!("struct Middle;\n{module}\nstruct Last;\n"),
            "struct Last",
        ),
    ] {
        session.keys(keys)?;
        session.wait_until("show the moved module selected", |screen| {
            let view = screen.contents();
            let rows = view
                .lines()
                .skip_while(|line| !line.contains("┌─Outline"))
                .skip(1)
                .map_while(|line| {
                    line.split_once("││")
                        .map(|(_, outline)| outline.trim_end_matches('│'))
                });
            let selected = rows
                .clone()
                .any(|row| row.trim_start().starts_with("> ") && row.contains("mod topic"));
            let last = rows
                .filter(|row| row.contains("mod topic") || row.contains("struct Last"))
                .last();
            selected
                && last.is_some_and(|row| row.contains(last_label))
                && !view.contains("Actions:")
        })?;
        assert_eq!(fs::read_to_string(&path)?, expected);
    }
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn message_bar_overflow_keeps_the_selected_formula_error_in_the_inspector() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown"])?;
    fs::write(root.join("notes.md"), "# Parent\n")?;
    fs::write(
        root.join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      a: {type: boolean, formula: "node.name +\n' ' +\nnode.name"}
      b: {type: boolean, formula: "node.name +\n' ' +\nnode.name"}
      score: {type: integer, formula: "node.name +\n' ' +\nnode.name"}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    let (master, slave) = pty::open_terminal(24)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("notes.md")?;
    session.open_selected_file()?;
    session.wait_for("E: 6")?;
    for (keys, help) in [
        ("o", "type to filter"),
        ("\r", "@create-node"),
        (">", "Filter:"),
    ] {
        session.keys(keys.as_bytes())?;
        session.wait_until(
            &format!("keep the red error count beside {help}"),
            |screen| {
                let width = screen.size().1.get();
                screen.contents().contains(help)
                    && screen.rows(0, width).enumerate().any(|(row, text)| {
                        text.ends_with("Errors: 6")
                            && screen
                                .cell(row as u16, width - 1)
                                .is_some_and(|cell| cell.fgcolor() == vt100::Color::Idx(1))
                    })
            },
        )?;
        if keys != "o" {
            session.keys(b"\x1b")?;
            session.wait_screen(&["E: 6"], &[help])?;
        }
    }
    session.keys(b"Eljjj\r")?;
    session.wait_until("show the type error under the score title", |screen| {
        screen
            .contents()
            .lines()
            .skip_while(|line| !line.contains("review.score properties"))
            .skip(1)
            .take(2)
            .any(|line| line.contains("expected Integer, got String"))
    })?;
    Ok(())
}

#[test]
fn message_bar_overflow_keeps_the_cause_and_path_of_a_failed_dependency() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown"])?;
    fs::write(root.join("notes.md"), "# Parent\n")?;
    fs::write(
        root.join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      a: {type: boolean, formula: "node.name +\n' ' +\nnode.name"}
      b: {type: boolean, formula: "node.name +\n' ' +\nnode.name"}
      first: {type: integer, formula: '2 / 0'}
      second: {type: integer, formula: 'node.properties.first'}
      third: {type: integer, formula: 'node.properties.second'}
      total: {type: integer, formula: 'node.properties.third'}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    let (master, slave) = pty::open_terminal(24)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("notes.md")?;
    session.open_selected_file()?;
    session.wait_for("E: 9")?;
    session.keys(b"Eljjjjjj\r")?;
    session.wait_until(
        "show the original cause and the dependency path",
        |screen| {
            let contents = screen.contents();
            let mut lines = contents
                .lines()
                .skip_while(|line| !line.contains("review.total properties"))
                .skip(1);
            lines
                .next()
                .is_some_and(|line| line.contains("Division by zero of Int(2)"))
                && lines.next().is_some_and(|line| {
                    line.contains("via review.third → review.second → review.first")
                })
        },
    )?;
    Ok(())
}

#[test]
fn message_bar_previews_creation_with_numbered_view_anchors() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown", "markdown-task"])?;
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nformats: {markdown: {}}\nviews: {markdown-task: {}}\n",
    )?;
    let notes = include_str!("../../../examples/notes.md");
    fs::write(root.join("notes.md"), notes)?;
    let views = root.join(".ardent/views/notes.md");
    fs::create_dir_all(&views)?;
    fs::write(
        views.join("markdown-task.yaml"),
        include_str!("../../../examples/.ardent/views/notes.md/markdown-task.yaml"),
    )?;
    let (master, slave) = pty::open_terminal(42)?;
    let mut session = Session::open(root, &slave, master)?;
    session.resize(&slave, 42, 120)?;
    session.wait_for("notes.md")?;
    session.open_selected_file()?;
    session.keys(b"j:>create markdown.checkbox --content review\r")?;
    session.wait_for("Apply reviewed edit?")?;
    assert_eq!(fs::read_to_string(root.join("notes.md"))?, notes);
    session.keys(b"\x1b")?;
    session.wait_screen(&["Inventory"], &["Apply reviewed edit?"])?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn message_bar_restores_stored_flags_and_new_answers_after_delayed_validation() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["rust"])?;
    fs::write(
        root.join(".ardent/config.yaml"),
        r#"schema: 1
formats: {rust: {}}
tag-definitions:
  review: {properties: {priority: integer}}
tag-extensions:
  rust.field: {tags: [review]}
"#,
    )?;
    let path = root.join("state.rs");
    let source = "struct State {}\n";
    fs::write(&path, source)?;
    let sidecar = root.join(".ardent/views/state.rs/@tags.yaml");
    let (master, slave) = pty::open_terminal(42)?;
    let mut session = Session::open(root, &slave, master)?;
    session.resize(&slave, 42, 140)?;
    session.wait_for("state.rs")?;
    session.open_selected_file()?;
    session.keys(b"j:>create rust.field --name items --priority bad\r")?;
    session.wait_for("declared-type:")?;
    session.keys(b"u32\r")?;
    session.wait_screen(
        &[
            ">create rust.field --name items --priority bad --declared-type u32",
            "review.priority",
        ],
        &["Apply reviewed edit?"],
    )?;
    session.keys(b"\x7f\x7f\x7f3\r")?;
    session.wait_for("Apply reviewed edit?")?;
    assert_eq!(fs::read_to_string(&path)?, source);
    assert!(!sidecar.exists());
    session.keys(b"y")?;
    session.wait_screen(&["Created ", "items"], &["Apply reviewed edit?"])?;
    assert!(fs::read_to_string(path)?.contains("items: u32"));
    assert!(fs::read_to_string(sidecar)?.contains("review.priority: 3"));
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn message_bar_creates_a_rust_function_only_after_approval() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["rust"])?;
    let path = root.join("engine.rs");
    let source = "impl Engine {}\n";
    fs::write(&path, source)?;
    let (master, slave) = pty::open_terminal(42)?;
    let mut session = Session::open(root, &slave, master)?;
    session.resize(&slave, 42, 110)?;
    session.wait_for("engine.rs")?;
    session.open_selected_file()?;
    session.keys(b"j:>create rust.fn --name reset\r")?;
    session.wait_screen(
        &["Actions:", "▸ 1 @create-node", "Apply reviewed edit?"],
        &["Enter create ·"],
    )?;
    session.keys(b"ljjjl")?;
    session.wait_screen(&["▸ file: engine.rs", "rust.fn", "reset"], &[])?;
    assert_eq!(fs::read_to_string(&path)?, source);
    session.keys(b"\x1b")?;
    session.wait_screen(&["impl Engine"], &["Actions:", "Apply reviewed edit?"])?;
    session.keys(b"o")?;
    session.wait_for("child-type:")?;
    session.keys(b"rust.fn\r")?;
    session.wait_for("⚬ name:")?;
    session.keys(b"reset\r")?;
    session.wait_screen(
        &["Actions:", "▸ 1 @create-node", "Apply reviewed edit?"],
        &["Enter create ·"],
    )?;
    session.keys(b"\rljjjl")?;
    session.wait_screen(&["▸ file: engine.rs", "rust.fn", "reset"], &[])?;
    session.keys(b"n")?;
    session.wait_screen(&["impl Engine"], &["Actions:", "Apply reviewed edit?"])?;
    assert_eq!(fs::read_to_string(&path)?, source);
    session.keys(b":>system.create rust.fn --name reset\r")?;
    session.wait_for("Apply reviewed edit?")?;
    assert_eq!(fs::read_to_string(&path)?, source);
    session.keys(b"y")?;
    session.wait_screen(&["Created ", "fn reset"], &["Apply reviewed edit?"])?;
    assert_eq!(
        fs::read_to_string(path)?,
        "impl Engine {\n    fn reset() {}\n}\n"
    );
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn creates_a_named_source_child_from_an_inline_draft() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["rust"])?;
    let path = root.join("engine.rs");
    fs::write(&path, "impl Engine {}\nimpl Default for Engine {}\n")?;
    let (master, slave) = pty::open_terminal(42)?;
    let mut session = Session::open(root, &slave, master)?;
    session.resize(&slave, 42, 110)?;
    session.wait_for("engine.rs")?;
    session.open_selected_file()?;
    session.keys(b"j")?;
    session.wait_for("impl Engine")?;
    session.keys(b"p")?;
    session.wait_screen(
        &["impl Engine properties", "▸ actions:", "create-node"],
        &["Loading…"],
    )?;
    session.select_lower_property_row("> ▸ base:", "▸ actions:")?;
    session.keys(b"l")?;
    session.select_lower_property_row("> ▾ actions:", "▸ @create-node")?;
    session.keys(b"p")?;
    session.select_lower_property_row("> ▸ base:", "▸ arguments:")?;
    let action = session.wait_selected_property("▸ arguments:")?;
    assert_eq!(
        selected_property_row(&action),
        Some("▸ arguments: [child-type]")
    );
    session.keys(b"ljl")?;
    session.select_lower_property_row("▾ child-type", "▸ allowed-values:")?;
    session.keys(b"ljp")?;
    session.wait_screen(
        &[
            "#rust.fn reference properties",
            "enabled: true",
            "granted-by: [rust.inherent-impl",
        ],
        &[],
    )?;
    session.keys(b"\x1b")?;
    session.wait_selected_property("▸ rust.fn")?;
    session.keys(b"t")?;
    session.wait_screen(&["#rust.fn properties", "name: rust.fn"], &[])?;
    session.keys(b"\x1b")?;
    session.wait_selected_property("▸ rust.fn")?;
    session.keys(b"\x1b")?;
    session.wait_selected_property("▸ @create-node")?;
    session.keys(b"qo")?;
    session.wait_screen(
        &["child-type: #rust.fn", "rust.doc-comment"],
        &["+ rust.fn", "┌─Child type", "> rust.fn"],
    )?;
    session.keys(b"\x1b[D")?;
    session.wait_screen(&["impl Engine"], &["child-type:"])?;
    session.keys(b"o")?;
    session.wait_for("child-type: #rust.fn")?;
    session.keys(b"rust.fn\r")?;
    session.wait_screen(
        &["rust.fn", "⚬ name:"],
        &["impl Engine properties", "child-type:"],
    )?;
    session.keys(b"\x1b")?;
    session.wait_screen(&["impl Engine"], &["⚬ name:"])?;
    session.keys(b"A")?;
    session.select_lower_property_row("> ▸", "▸ @create-node")?;
    session.keys(b"\r")?;
    session.wait_screen(&["> ▸ @create-node"], &["child-type:"])?;
    session.keys(b"lj\r")?;
    session.wait_screen(&["rust.fn", "⚬ name:"], &["Actions:"])?;
    session.keys(b"reset\r")?;
    session.wait_for("Apply reviewed edit?")?;
    assert_eq!(
        fs::read_to_string(&path)?,
        "impl Engine {}\nimpl Default for Engine {}\n"
    );
    session.keys(b"y")?;
    session.wait_until("select the new function", |screen| {
        let view = screen.contents();
        view.contains("Created ")
            && view
                .lines()
                .filter_map(|row| row.split_once("││"))
                .any(|(_, row)| row.trim_start().starts_with("> ") && row.contains("fn reset"))
    })?;
    assert_eq!(
        fs::read_to_string(path)?,
        "impl Engine {\n    fn reset() {}\n}\nimpl Default for Engine {}\n"
    );
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn picker_creates_and_edits_a_rust_field_and_markdown_checkbox() -> io::Result<()> {
    for (format, file, source, child, arguments, property, replacement, expected) in [
        (
            "rust",
            "a.rs",
            "struct Counters {}\n",
            "rust.field",
            &b"u32\r"[..],
            "declared-type",
            &b"\x7f\x7f\x7fu64\r"[..],
            "count: u64",
        ),
        (
            "markdown",
            "a.md",
            "- keep\n",
            "markdown.checkbox",
            &b"review\r"[..],
            "checked",
            &b"\x1b[B\r"[..],
            "- [x] review",
        ),
    ] {
        let project = common::temp_dir()?;
        let root = project.path();
        common::create_project(root, &[format])?;
        let path = root.join(file);
        fs::write(&path, source)?;
        let (master, slave) = pty::open_terminal(42)?;
        let mut session = Session::open(root, &slave, master)?;
        session.resize(&slave, 42, 110)?;
        session.wait_for(file)?;
        session.open_selected_file()?;
        session.keys(b"j>")?;
        session.wait_for(">system.create")?;
        session.keys(b"create\r")?;
        session.wait_until("open the creation draft", |screen| {
            let text = screen.contents();
            text.contains("child-type:") || text.contains("⚬ name:") || text.contains("⚬ content:")
        })?;
        session.keys(b"\x1b")?;
        session.wait_screen(&["Outline"], &["child-type:", "⚬ name:", "⚬ content:"])?;
        assert_eq!(fs::read_to_string(&path)?, source);
        session.keys(b"A")?;
        session.select_lower_property_row("▸", "▸ @create-node")?;
        session.keys(b"l")?;
        session.select_lower_property_row("▾ @create-node", &format!("▸ {child}"))?;
        session.keys(b"\r")?;
        let initial = if format == "rust" {
            "name:"
        } else {
            "content:"
        };
        session.wait_screen(&[child, &format!("⚬ {initial}")], &[])?;
        if format == "rust" {
            session.keys(b"count\r")?;
            session.wait_screen(&["⚬ declared-type:"], &["⚬ name:", "Apply reviewed edit?"])?;
            assert_eq!(fs::read_to_string(&path)?, source);
        }
        session.keys(arguments)?;
        session.wait_for("Apply reviewed edit?")?;
        assert_eq!(fs::read_to_string(&path)?, source);
        session.keys(b"y")?;
        let label = if format == "rust" { "count" } else { "item.2" };
        session.wait_until("finish creation and select the child", |screen| {
            let view = screen.contents();
            view.contains("Created ")
                && view
                    .lines()
                    .filter_map(|line| line.split_once("││"))
                    .any(|(_, row)| row.trim_start().starts_with("> ") && row.contains(label))
        })?;
        session.keys(b"A")?;
        session.select_lower_property_row("▸", "▸ @set-property")?;
        session.keys(b"l")?;
        session.select_lower_property_row("▾ @set-property", &format!("▸ {property}"))?;
        session.keys(b"\r")?;
        session.wait_for("Editing")?;
        let before_approval = fs::read_to_string(&path)?;
        session.keys(replacement)?;
        session.wait_screen(&["Enter apply", file, "old:", "new:"], &[])?;
        assert_eq!(fs::read_to_string(&path)?, before_approval);
        session.keys(b"\r")?;
        session.wait_until("save the edited property", |_| {
            fs::read_to_string(&path).is_ok_and(|s| s.contains(expected))
        })?;
        assert!(fs::read_to_string(path)?.contains(expected));
        session.keys(b"\x1bq")?;
    }
    Ok(())
}

#[test]
fn picker_preserves_multiline_markdown_without_asking_for_a_domain_value() -> io::Result<()> {
    for (child, argument, text, block) in [
        (
            "markdown.code",
            "code",
            &b"first\x1b\r    second"[..],
            "```\nfirst\n    second\n```",
        ),
        (
            "markdown.front_matter",
            "content",
            &b"first: one\x1b\rsecond: two"[..],
            "---\nfirst: one\nsecond: two\n---",
        ),
    ] {
        let project = common::temp_dir()?;
        let root = project.path();
        common::create_project(root, &["markdown"])?;
        let config = format!(
            "schema: 1\nformats: {{markdown: {{}}}}\ntag-definitions:\n  review: {{color: '#123456', properties: {{note: {{type: string, required: true}}}}}}\ntag-extensions:\n  {child}: {{tags: [{{tag: review, required: true}}]}}\n"
        );
        fs::write(root.join(".ardent/config.yaml"), config)?;
        let path = root.join("note.md");
        let sidecar = root.join(".ardent/views/note.md/@tags.yaml");
        let before = "# Start\n";
        fs::write(&path, before)?;
        let (master, slave) = pty::open_terminal(42)?;
        let mut session = Session::open(root, &slave, master)?;
        session.resize(&slave, 42, 110)?;
        session.wait_for("note.md")?;
        session.open_selected_file()?;
        session.keys(b"A")?;
        session.select_lower_property_row("▸", "▸ @create-node")?;
        session.keys(b"l")?;
        session.select_lower_property_row("▾ @create-node", &format!("▸ {child}"))?;
        session.keys(b"\r")?;
        session.wait_screen(
            &[child, &format!("⚬ {argument}:"), "Alt+Enter newline"],
            &[],
        )?;
        session.keys(text)?;
        session.keys(b"\r")?;
        session.wait_for("Apply reviewed edit?")?;
        assert_eq!(fs::read_to_string(&path)?, before);
        assert!(!sidecar.exists());
        session.keys(b"y")?;
        session.wait_for("Created ")?;
        let source = fs::read_to_string(&path)?;
        assert!(source.contains(block), "{source}");
        assert!(!sidecar.exists());
        session.wait_for("E: 1")?;
        session.keys(b"El")?;
        session.wait_screen(&["Errors  note.md", "review.note"], &[])?;
        session.keys(b"q")?;
        session.wait_screen(&["Outline  note.md"], &["Errors  note.md"])?;
        session.keys(b"q")?;
        session.wait_restored()?;
        assert!(session.child.wait()?.success());
    }
    Ok(())
}

#[test]
fn explains_rust_function_grants_and_available_actions_without_writing() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["rust"])?;
    let path = root.join("engine.rs");
    let source = "fn reset() {}\n";
    fs::write(&path, source)?;
    let (master, slave) = pty::open_terminal(42)?;
    let mut session = Session::open(root, &slave, master)?;
    session.resize(&slave, 42, 110)?;
    session.wait_for("engine.rs")?;
    session.open_selected_file()?;
    session.wait_screen(&["engine.rs"], &["jk move", "q/Esc close"])?;
    session.keys(b"?")?;
    session.wait_screen(
        &[
            "T browse tags · S settings · t assign tag",
            "jk move · hl fold",
            "Tab properties · p property list · m resize",
        ],
        &["hjkl move"],
    )?;
    session.keys(b"\x0a")?; // Ctrl+j focuses Source.
    session.wait_screen(
        &["│ hjkl move · Tab properties · p property list · m resize"],
        &["jk move · hl fold"],
    )?;
    session.keys(b"p")?;
    session.wait_screen(
        &["engine.rs properties", "p property · t tag"],
        &["hjkl move"],
    )?;
    session.keys(b"q")?;
    session.wait_screen(&["hjkl move · Tab properties"], &["engine.rs properties"])?;
    session.keys(b"\x0bjp")?; // Ctrl+k returns to Outline before inspecting the function.
    session.wait_screen(
        &[
            "fn reset properties",
            "children:",
            "actions:",
            "delete-node",
        ],
        &["Loading…"],
    )?;
    session.keys(b"t")?;
    session.wait_screen(
        &[
            "#rust.fn properties",
            "▸ actions:",
            "│ jk move · hl fold · p property · t tag · Tab group · Shift+Tab all groups · q/Esc close",
        ],
        &["Tag definition:", "set-property declared-type", " › "],
    )?;
    session.select_lower_property_row("> ▸ base:", "▸ actions:")?;
    session.keys(b"l")?;
    session.select_lower_property_row("> ▾ actions:", "▸ @set-property")?;
    session.wait_for("@set-property: Sets a source property on a node.")?;
    session.resize(&slave, 42, 43)?;
    session.wait_screen(&["@set-property: Sets a so..."], &["a node."])?;
    session.keys(b"l")?;
    session.wait_screen(&["description: Sets a"], &["property on a node."])?;
    session.resize(&slave, 42, 110)?;
    session.wait_for("description: Sets a source property on a node.")?;
    session.keys(b"h")?;
    session.keys(b"p")?;
    session.wait_screen(
        &[
            "@set-property properties",
            "name: set-property",
            "base: @system.action ",
            "arguments: [property, value]",
        ],
        &[],
    )?;
    session.select_lower_property_row("> ▸ base:", "▸ arguments:")?;
    session.keys(b"ljl")?;
    session.select_lower_property_row("▾ property", "▸ allowed-values:")?;
    session.keys(b"l")?;
    session.select_lower_property_row("▾ allowed-values:", "▸ visibility")?;
    session.keys(b"p")?;
    session.wait_screen(
        &["⁘rust.vis-item.visibility properties", "name: visibility"],
        &[],
    )?;
    session.keys(b"\x1b")?;
    session.wait_selected_property("▸ visibility")?;
    session.keys(b"\x1b")?;
    session.wait_selected_property("▸ @set-property")?;
    session.keys(b"q")?;
    session.keys(b"A")?;
    session.wait_screen(
        &[
            "┌ Actions: engine.rs#fn reset ",
            "│ jk move · hl fold · q/Esc close",
            "▸ @set-property: Sets a source property on a node.",
        ],
        &[
            "▸ visibility",
            "▸ return-type",
            "Target:",
            "engine.rs#fn reset/return",
            "▸ value",
        ],
    )?;
    session.keys(b"?")?;
    session.wait_screen(&["▸ @set-property"], &["q/Esc close"])?;
    session.select_lower_property_row("> ▸", "▸ @set-property")?;
    session.keys(b"l")?;
    session.select_lower_property_row("> ▾ @set-property", "▸ return-type")?;
    session.keys(b"l")?;
    session.wait_screen(&["▾ return-type", "▸ value"], &[])?;
    session.select_lower_property_row("▾ return-type", "▸ value")?;
    session.keys(b"l")?;
    session.wait_screen(&["▾ value", "⚬ required: true", "⚬ type: String"], &[])?;
    session.keys(b"hhh")?;
    session.wait_screen(&["▸ return-type"], &["▸ value"])?;
    session.keys(b"q")?;
    session.wait_screen(&["fn reset"], &["Actions: engine.rs"])?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    assert_eq!(fs::read_to_string(path)?, source);
    Ok(())
}

#[test]
fn switches_one_instances_visibility_action_off_and_on() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["rust"])?;
    let source = "fn first() {}\nfn second() {}\n";
    fs::write(root.join("lib.rs"), source)?;
    let open = || -> io::Result<Session> {
        let (master, slave) = pty::open_terminal(42)?;
        let mut session = Session::open(root, &slave, master)?;
        session.resize(&slave, 42, 110)?;
        session.wait_for("lib.rs")?;
        session.open_selected_file()?;
        session.keys(b"jp")?;
        session.wait_screen(
            &["fn first properties", "▸ actions:", "delete-node"],
            &["Loading…"],
        )?;
        session.select_lower_property_row("> ▸ base:", "▸ actions:")?;
        session.keys(b"l")?;
        session.select_lower_property_row("> ▾ actions:", "▸ @set-property")?;
        session.keys(b"p")?;
        session.select_lower_property_row("> ▸ base:", "▸ arguments:")?;
        session.keys(b"ljl")?;
        session.select_lower_property_row("▾ property", "▸ allowed-values:")?;
        session.keys(b"l")?;
        session.select_lower_property_row("▾ allowed-values:", "▸ visibility")?;
        session.keys(b"lj")?;
        Ok(session)
    };

    for (before, after) in [("true", "false"), ("false", "true")] {
        let mut session = open()?;
        session.wait_selected_property(&format!("⚬ enabled: {before}"))?;
        let sidecar = root.join(".ardent/views/lib.rs/@tags.yaml");
        let before_edit = fs::read(&sidecar).ok();
        let movement = if after == "true" {
            b"\x1b[B"
        } else {
            b"\x1b[A"
        };
        session.keys(b"e")?;
        session.wait_screen(
            &["Editing", &format!("⚬ enabled: {before}"), "true", "false"],
            &[],
        )?;
        session.keys(movement)?;
        session.wait_screen(&["Editing", &format!("⚬ enabled: {after}")], &[])?;
        session.keys(b"\x1b")?;
        session.wait_screen(&[&format!("⚬ enabled: {before}")], &["Editing"])?;
        assert_eq!(fs::read(&sidecar).ok(), before_edit);
        session.keys(b"e")?;
        session.wait_screen(
            &["Editing", &format!("⚬ enabled: {before}"), "true", "false"],
            &[],
        )?;
        session.keys(movement)?;
        session.keys(b"\r")?;
        let saved = format!("⚬ enabled: {after}");
        session.wait_until("save the selected visibility permission", |screen| {
            let text = screen.contents();
            !text.contains("Editing")
                && !text.contains("Saving…")
                && selected_property_row(&text).is_some_and(|row| row.starts_with(&saved))
        })?;
        session.keys(b"qA")?;
        session.wait_for("Actions: lib.rs#fn first")?;
        session.select_lower_property_row("> ▸", "▸ @set-property")?;
        session.keys(b"l")?;
        if after == "false" {
            session.select_lower_property_row("> ▾ @set-property", "▸ visibility (disabled)")?;
            session.keys(b"\r")?;
            session.wait_screen(&["Actions:", "▸ visibility (disabled)"], &["Editing"])?;
            session.keys(b"qjA")?;
            session.wait_for("Actions: lib.rs#fn second")?;
            session.select_lower_property_row("> ▸", "▸ @set-property")?;
            session.keys(b"l")?;
        }
        session.wait_screen(&["▸ visibility"], &["visibility (disabled)", "Loading…"])?;
        session.keys(b"qq")?;
        session.wait_restored()?;
        assert!(session.child.wait()?.success());
        let text = fs::read_to_string(&sidecar)?;
        if after == "false" {
            assert!(text.contains("set-property rust.vis-item.visibility"));
            fs::write(
                sidecar,
                text.replace(
                    "set-property rust.vis-item.visibility",
                    "set rust.fn.visibility",
                ),
            )?;
        } else {
            assert!(!text.contains("disabled-actions"));
        }
    }
    assert_eq!(fs::read_to_string(root.join("lib.rs"))?, source);
    Ok(())
}

#[test]
fn declares_an_empty_property_on_one_function_and_reopens_it() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["rust"])?;
    let source = "fn parse() {}\nfn sibling() {}\n";
    let path = root.join("engine.rs");
    fs::write(&path, source)?;
    for first_open in [true, false] {
        let (master, slave) = pty::open_terminal(52)?;
        let mut session = Session::open(root, &slave, master)?;
        session.resize(&slave, 52, 120)?;
        session.wait_for("engine.rs")?;
        session.open_selected_file()?;
        session.keys(b"jp")?;
        session.wait_for("fn parse properties")?;
        if first_open {
            session.keys(b"o")?;
            session.wait_for("system.root.name")?;
            session.keys(b"review-note\r")?;
            session.wait_for("system.property.type")?;
            session.keys(b"\r")?;
            session.wait_for("Unrestricted")?;
            session.keys(b"\r")?;
        }
        session.wait_screen(
            &["fn parse properties", "review-note:"],
            &["Saving…", "Unrestricted"],
        )?;
        session.keys(b"q]p")?;
        session.wait_screen(&["fn sibling properties"], &["review-note:"])?;
        session.keys(b"qq")?;
        session.wait_restored()?;
        assert!(session.child.wait()?.success());
    }
    assert_eq!(fs::read_to_string(path)?, source);
    Ok(())
}

#[test]
fn edits_rust_function_properties_inline_and_in_the_full_list() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["rust"])?;
    File::options()
        .append(true)
        .open(root.join(".ardent/config.yaml"))?
        .write_all(b"tag-extensions:\n  rust.fn:\n    property-overrides:\n      return-type: {show-when-empty: false}\n")?;
    let path = root.join("engine.rs");
    fs::write(&path, "fn reset() {}\n")?;
    let (master, slave) = pty::open_terminal(30)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("engine.rs")?;
    session.open_selected_file()?;
    session.keys(b"j\t")?;
    session.wait_screen(
        &["⚬ visibility:"],
        &["⚬ return-type:", "fn reset properties"],
    )?;
    session.keys(b"e")?;
    session.wait_for("Editing")?;
    session.keys(b"pub\r")?;
    session.wait_screen(&["⚬ visibility: pub"], &["Editing", "Saving…"])?;
    assert_eq!(fs::read_to_string(&path)?, "pub fn reset() {}\n");
    session.keys(b"e(crate)\r")?;
    session.wait_screen(&["⚬ visibility: pub(crate)"], &["Editing", "Saving…"])?;
    assert_eq!(fs::read_to_string(&path)?, "pub(crate) fn reset() {}\n");

    session.keys(b"\x1b")?;
    session.wait_until("return to the function", |screen| {
        screen.contents().lines().any(|row| {
            row.split_once("││").is_some_and(|(_, outline)| {
                outline.trim_start().starts_with("> ") && outline.contains("fn reset")
            })
        })
    })?;
    session.keys(b"p")?;
    session.wait_screen(
        &[
            "fn reset properties",
            "> ▸ base: #rust.fn",
            "⚬ return-type:",
        ],
        &[],
    )?;
    session.select_lower_property_row("> ▸ base:", "⚬ return-type:")?;
    session.wait_for("> ⚬ return-type:")?;
    session.keys(b"eu32\r")?;
    session.wait_screen(&["> ⚬ return-type: u32"], &["Editing", "Saving…"])?;
    assert_eq!(
        fs::read_to_string(&path)?,
        "pub(crate) fn reset() -> u32 {}\n"
    );
    session.keys(b"e\x7f\x7f64\r")?;
    session.wait_screen(&["> ⚬ return-type: u64"], &["Editing", "Saving…"])?;
    assert_eq!(
        fs::read_to_string(&path)?,
        "pub(crate) fn reset() -> u64 {}\n"
    );
    session.keys(b"qq")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn edits_a_parameter_and_body_contents_in_the_outline() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["rust"])?;
    let path = root.join("engine.rs");
    fs::write(&path, "fn reset(mut count: u32) {}\n")?;
    let (master, slave) = pty::open_terminal(42)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("engine.rs")?;
    session.open_selected_file()?;
    session.keys(b"jljlj")?;
    session.wait_for("count")?;
    session.keys(b"A")?;
    session.select_lower_property_row("> ▸", "▸ @set-property")?;
    session.keys(b"l")?;
    session.wait_screen(&["Actions:", "▸ name", "▸ declared-type"], &[])?;
    session.select_lower_property_row("> ▾ @set-property", "▸ name")?;
    session.keys(b"\r")?;
    session.wait_screen(
        &["count properties", "name*: count", "Editing"],
        &["Actions:"],
    )?;
    session.keys(b"\x1b")?;
    session.wait_screen(&["count properties"], &["Editing"])?;
    session.keys(b"q")?;
    session.wait_screen(&["count"], &["count properties"])?;
    session.keys(b"e")?;
    session.keys(&[0x7f; 5])?;
    session.keys(b"total\r")?;
    session.wait_until("save the parameter name", |_| {
        fs::read_to_string(&path).is_ok_and(|s| s == "fn reset(mut total: u32) {}\n")
    })?;
    session.wait_screen(&["total"], &["Saving…", "Editing"])?;
    session.keys(b"p")?;
    session.select_lower_property_row("> ▸ base:", "⚬ name*: total")?;
    session.keys(b"e")?;
    session.keys(&[0x7f; 5])?;
    session.keys(b"sum\r")?;
    session.wait_screen(
        &["sum properties", "> ⚬ name*: sum"],
        &["Saving…", "Editing"],
    )?;
    assert_eq!(fs::read_to_string(&path)?, "fn reset(mut sum: u32) {}\n");
    session.keys(b"q\t")?;
    session.wait_for("⚬ declared-type: u32")?;
    session.keys(b"e\x7f\x7f64\r")?;
    session.wait_until("save the parameter type", |_| {
        fs::read_to_string(&path).is_ok_and(|s| s == "fn reset(mut sum: u64) {}\n")
    })?;
    session.wait_screen(
        &["⚬ declared-type: u64"],
        &["Editing", "Saving…", "INSERT", "NORMAL"],
    )?;
    session.wait_selected_property("⚬ declared-type: u64")?;
    session.keys(b"qkkp")?;
    session.wait_for("fn reset properties")?;
    session.select_lower_property_row("> ▸ base:", "▸ children:")?;
    session.keys(b"l")?;
    session.select_lower_property_row("> ▾ children:", "▸ body")?;
    session.keys(b"el")?;
    session.wait_screen(
        &["fn reset properties", "base: #rust.body"],
        &["─ system.node.content "],
    )?;
    session.select_lower_property_row("▾ body", "⚬ show-when-empty: false")?;
    session.keys(b"e\x1b[B\r")?;
    session.wait_screen(
        &["fn reset properties", "⚬ show-when-empty: true"],
        &[
            "⚬ show-when-empty: false",
            "no longer available",
            "Editing",
            "Saving…",
        ],
    )?;
    session.keys(b"qjjje")?;
    session.wait_for("─ system.node.content ")?;
    session.keys(b"let copy = sum;\x1b\rlet _ = copy;\r")?;
    session.wait_until("save the visible function body", |_| {
        fs::read_to_string(&path).is_ok_and(|s| {
            s == "fn reset(mut sum: u64) {\n    let copy = sum;\n    let _ = copy;\n}\n"
        })
    })?;
    session.wait_screen(
        &["body"],
        &["fn reset properties", "─ system.node.content ", "Saving…"],
    )?;
    session.keys(b"p")?;
    session.wait_for("body properties")?;
    session.select_lower_property_row("> ▸ base:", "⚬ content:")?;
    session.keys(b"e")?;
    session.wait_screen(
        &["─ system.node.content ", "let copy = sum;", "let _ = copy;"],
        &["Saving…"],
    )?;
    session.keys(b"\x1b\rlet done = true;\r")?;
    session.wait_until("save the body from its content property", |_| {
        fs::read_to_string(&path).is_ok_and(|s| {
            s == "fn reset(mut sum: u64) {\n    let copy = sum;\n    let _ = copy;\n    let done = true;\n}\n"
        })
    })?;
    session.wait_screen(&["body properties"], &["─ system.node.content ", "Saving…"])?;
    session.keys(b"qq")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn edit_a_receivers_form_in_the_outline_and_a_bindings_mutability_in_properties() -> io::Result<()>
{
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["rust"])?;
    let path = root.join("gauge.rs");
    fs::write(
        &path,
        "impl Gauge { fn observe(&self, buffer: &mut Vec<u8>) {} }\n",
    )?;
    let (master, slave) = pty::open_terminal(42)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("gauge.rs")?;
    session.open_selected_file()?;
    session.keys(b"jljljlje")?;
    session.wait_for("Editing")?;
    session.keys(&[0x7f; 5])?;
    session.keys(b"&mut self\r")?;
    session.wait_until("change the form of self", |_| {
        fs::read_to_string(&path)
            .is_ok_and(|s| s == "impl Gauge { fn observe(&mut self, buffer: &mut Vec<u8>) {} }\n")
    })?;
    session.wait_screen(&["self"], &["Editing", "Saving…"])?;
    session.keys(b"p")?;
    session.wait_screen(&["self properties", "receiver-form*: &mut self"], &[])?;
    session.keys(b"qjp")?;
    session.wait_for("buffer properties")?;
    session.select_lower_property_row("> ▸ base:", "⚬ binding-mutable: false")?;
    session.keys(b"e\x1b[B\r")?;
    session.wait_screen(&["⚬ binding-mutable: true"], &["Editing", "Saving…"])?;
    assert_eq!(
        fs::read_to_string(&path)?,
        "impl Gauge { fn observe(&mut self, mut buffer: &mut Vec<u8>) {} }\n"
    );
    session.keys(b"qq")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn fills_empty_instance_properties_on_the_tagged_observe_method() -> io::Result<()> {
    use ardent_core::view::{FieldValue, ViewFile};

    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["rust"])?;
    fs::OpenOptions::new()
        .append(true)
        .open(root.join(".ardent/config.yaml"))?
        .write_all(
            b"tag-definitions:
  issue: {color: '#888888', properties: {priority: integer}}
  review: {tags: [issue], color: '#0000ff', properties: {reviewer: string, priority: integer, status: {type: string, allowed-values: []}}}
",
        )?;
    let source = include_str!("../../../examples/rust/gauge.rs");
    let path = root.join("gauge.rs");
    fs::write(&path, source)?;
    let dir = root.join(".ardent/views/gauge.rs");
    fs::create_dir_all(&dir)?;
    let tags = dir.join("@tags.yaml");
    fs::write(
        &tags,
        include_str!("../../../examples/.ardent/views/rust/gauge.rs/@tags.yaml")
            .replace("rust/gauge.rs#", "gauge.rs#"),
    )?;
    let open = || -> io::Result<Session> {
        let (master, slave) = pty::open_terminal(42)?;
        let mut session = Session::open(root, &slave, master)?;
        session.resize(&slave, 70, 110)?;
        session.wait_for("gauge.rs")?;
        session.open_selected_file()?;
        session.keys(b"jjl")?;
        session.wait_for("impl Observe for Gauge")?;
        session.keys(b"jjjjjl")?;
        session.wait_for("fn observe")?;
        session.keys(b"jjjp")?;
        session.wait_screen(
            &[
                "fn observe properties",
                "⚬ name*: observe",
                "┄ #rust.fn",
                "┄ #review",
                "reviewer: Ada",
                "issue.priority:",
                "review.priority:",
            ],
            &[],
        )?;
        Ok(session)
    };

    {
        let mut session = open()?;
        session.select_lower_property_row("> ▸ base:", "⚬ status:")?;
        session.keys(b"epaused\r")?;
        session.wait_screen(&["⚬ status: paused"], &["Editing", "Saving…"])?;
        session.keys(b"qq")?;
        session.wait_restored()?;
        assert!(session.child.wait()?.success());
    }
    let mut session = open()?;
    let mut selected = "> ▸ base:".to_owned();
    for (field, value) in [
        ("description", "Sensor reading"),
        ("issue.priority", "3"),
        ("review.priority", "1"),
    ] {
        session.select_lower_property_row(&selected, &format!("⚬ {field}:"))?;
        session.keys(format!("e{value}\r").as_bytes())?;
        selected = format!("> ⚬ {field}: {value}");
        session.wait_screen(&[&selected], &["no longer available", "Editing", "Saving…"])?;
    }
    session.keys(b"qq")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    let saved = ViewFile::from_yaml(&fs::read_to_string(&tags)?).map_err(io::Error::other)?;
    assert_eq!(saved.entries.len(), 1);
    let fields = &saved.entries[0].fields;
    for (key, value) in [
        (
            "system.root.description",
            FieldValue::Text("Sensor reading".into()),
        ),
        ("issue.priority", FieldValue::Integer(3)),
        ("review.priority", FieldValue::Integer(1)),
        ("review.reviewer", FieldValue::Text("Ada".into())),
        ("review.status", FieldValue::Text("paused".into())),
    ] {
        assert_eq!(fields.get(key), Some(&value));
    }
    assert_eq!(fs::read_to_string(path)?, source);

    let mut reopened = open()?;
    reopened.wait_screen(
        &[
            "⚬ description: Sensor reading",
            "⚬ issue.priority: 3",
            "⚬ review.priority: 1",
        ],
        &[],
    )?;
    let view = reopened.wait_screen(
        &["▸ actions:", "delete-node", "▸ children:", "┄ #review"],
        &["┄ #system.root", "Loading…"],
    )?;
    let sections = view
        .lines()
        .filter(|line| line.contains("┄"))
        .collect::<Vec<_>>();
    assert_eq!(sections.len(), 2);
    assert!(sections[0].contains("#rust.fn") && sections[1].contains("#review"));
    reopened.select_lower_property_row("> ▸ base:", "▸ actions:")?;
    reopened.keys(b"l")?;
    reopened.select_lower_property_row("> ▾ actions:", "▸ @set-property")?;
    reopened.keys(b"p")?;
    reopened.select_lower_property_row("> ▸ base:", "▸ arguments:")?;
    reopened.keys(b"ljl")?;
    reopened.select_lower_property_row("▾ property", "▸ allowed-values:")?;
    reopened.keys(b"l")?;
    reopened.select_lower_property_row("▾ allowed-values:", "▸ visibility")?;
    reopened.keys(b"p")?;
    reopened.wait_screen(
        &["⁘rust.vis-item.visibility properties", "name: visibility"],
        &[],
    )?;
    reopened.keys(b"\x1b")?;
    reopened.wait_selected_property("▸ visibility")?;
    reopened.keys(b"lj")?;
    reopened.wait_selected_property("⚬ enabled: false")?;
    reopened.wait_screen(
        &["granted-by: [rust.vis-item", "arguments: [property, value]"],
        &[],
    )?;
    reopened.keys(b"e")?;
    reopened.wait_screen(&["⚬ enabled: false"], &["Editing"])?;
    reopened.keys(b"kh")?;
    reopened.select_lower_property_row("▸ visibility", "▸ return-type")?;
    reopened.keys(b"l")?;
    reopened.wait_screen(
        &[
            "enabled: true",
            "granted-by: [rust.fn",
            "arguments: [property, value]",
        ],
        &[],
    )?;
    reopened.keys(b"qp")?;
    reopened.select_lower_property_row("> ▸ base:", "⚬ visibility:")?;
    reopened.keys(b"ep")?;
    reopened.wait_screen(
        &[
            "⁘rust.vis-item.visibility properties",
            "The visibility modifier written on",
            "name: visibility",
        ],
        &["Editing"],
    )?;
    reopened.keys(b"qq")?;
    reopened.wait_restored()?;
    assert!(reopened.child.wait()?.success());
    Ok(())
}

#[test]
fn edits_the_empty_visibility_setting_for_the_rust_function_property() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["rust"])?;
    let source = "fn first() {}\npub fn second() {}\n";
    let path = root.join("engine.rs");
    fs::write(&path, source)?;
    let (master, slave) = pty::open_terminal(40)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("engine.rs")?;
    session.open_selected_file()?;
    session.keys(b"jp")?;
    session.select_lower_property_row("> ▸ base:", "⚬ visibility:")?;
    session.keys(b"p")?;
    session.wait_for("⁘rust.vis-item.visibility properties")?;
    session.select_lower_property_row("▸ base:", "⚬ show-when-empty:")?;
    session.wait_for("> ⚬ show-when-empty: true")?;
    session.keys(b"e\x1b[A\r")?;
    session.wait_screen(&["> ⚬ show-when-empty: false"], &["Editing", "Saving…"])?;
    session.keys(b"q\t")?;
    session.wait_screen(
        &["⚬ return-type:"],
        &["⚬ visibility:", "⁘rust.vis-item.visibility properties"],
    )?;
    session.keys(b"qp")?;
    session.wait_screen(
        &["fn first properties", "⚬ visibility:", "⚬ return-type:"],
        &[],
    )?;
    session.keys(b"qj\t")?;
    session.wait_screen(
        &["⚬ visibility: pub", "⚬ return-type:"],
        &["fn second properties"],
    )?;
    session.keys(b"\tkpt")?;
    session.wait_screen(&["#rust.fn properties", "▸ children:", "▸ actions:"], &[])?;
    session.select_lower_property_row("> ▸ base:", "⚬ visibility:")?;
    session.wait_for("> ⚬ visibility:")?;
    session.keys(b"p")?;
    session.select_lower_property_row("▸ base:", "⚬ show-when-empty:")?;
    session.wait_for("> ⚬ show-when-empty: false")?;
    session.keys(b"e\x1b[B\r")?;
    session.wait_screen(&["> ⚬ show-when-empty: true"], &["Editing", "Saving…"])?;
    session.keys(b"q")?;
    session.wait_screen(
        &["⚬ visibility:", "⚬ return-type:"],
        &["⁘rust.vis-item.visibility properties"],
    )?;
    assert_eq!(fs::read_to_string(path)?, source);
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn edits_a_child_default_in_the_rust_tag_catalog() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["rust"])?;
    fs::OpenOptions::new()
        .append(true)
        .open(root.join(".ardent/config.yaml"))?
        .write_all(
            b"tag-definitions:\n  review: {color: '#4477aa', properties: {reviewer: string}}\n",
        )?;
    let source = "fn first() {}\nfn second() {}\n";
    let path = root.join("engine.rs");
    fs::write(&path, source)?;
    let (master, slave) = pty::open_terminal(42)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("engine.rs")?;
    session.open_selected_file()?;
    session.keys(b"j")?;
    open_generic_params_default(&mut session)?;
    session.wait_for("> ⚬ show-when-empty: false")?;
    session.keys(b"p")?;
    session.wait_for("⁘system.root.show-when-empty properties")?;
    session.keys(b"\x1b")?;
    session.wait_for("> ⚬ show-when-empty: false")?;
    session.keys(b"e\x1b[B\r")?;
    session.wait_screen(&["> ⚬ show-when-empty: true"], &["Editing", "Saving…"])?;
    session.keys(b"ql")?;
    session.wait_screen(
        &["fn first", "generic-params", "fn second"],
        &["properties ─"],
    )?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());

    let (master, slave) = pty::open_terminal(42)?;
    let mut reopened = Session::open(root, &slave, master)?;
    reopened.wait_for("engine.rs")?;
    reopened.open_selected_file()?;
    reopened.keys(b"jjl")?;
    reopened.wait_screen(&["fn second", "generic-params"], &["properties ─"])?;
    let config = root.join(".ardent/config.yaml");
    assert!(fs::read_to_string(&config)?.contains("system.root.show-when-empty: true"));
    open_generic_params_default(&mut reopened)?;
    reopened.wait_for("> ⚬ show-when-empty: true")?;
    reopened.keys(b"e\x1b[B\r")?;
    reopened.wait_screen(&["> ⚬ show-when-empty: false"], &["Editing", "Saving…"])?;
    reopened.keys(b"q")?;
    reopened.wait_screen(
        &["fn first", "fn second"],
        &["generic-params", "properties ─"],
    )?;
    reopened.keys(b"q")?;
    reopened.wait_restored()?;
    assert!(reopened.child.wait()?.success());
    assert_eq!(fs::read_to_string(path)?, source);
    assert!(!fs::read_to_string(config)?.contains("system.root.show-when-empty:"));
    Ok(())
}

fn open_generic_params_default(session: &mut Session) -> io::Result<()> {
    session.keys(b"pt")?;
    session.wait_for("#rust.fn properties")?;
    session.select_lower_property_row("> ▸ base:", "▸ children:")?;
    session.keys(b"ljl")?;
    session.wait_screen(&["#rust.fn properties", "▾ generic-params"], &["reviewer:"])?;
    session.keys(b"p")?;
    session.wait_screen(
        &[
            "#rust.fn → generic-params properties",
            "base: #rust.generic-params",
        ],
        &["reviewer:"],
    )?;
    session.select_lower_property_row("> ▸ base:", "⚬ show-when-empty:")
}

#[test]
fn switches_global_themes_and_recovers_while_reading() -> io::Result<()> {
    use ardent_core::layout;
    use vt100::Color::{Idx, Rgb};

    let project = common::temp_dir()?;
    let home = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown"])?;
    fs::write(root.join("notes.md"), "# One\n\n# Two\n")?;
    let dir = root.join(layout::ARDENT_DIR);
    let original = fs::read_to_string(dir.join("config.yaml"))?;
    // The watcher treats an empty file between truncation and write as a missing schema.
    let write_config = |text: &str| layout::write_atomic(&dir, "config.yaml", text.as_bytes());
    write_config(&format!("{original}\ntheme: catppuccin\n"))?;
    let user = home.path().join("ardent");
    let themes = user.join("themes");
    fs::create_dir_all(&themes)?;
    let example = include_str!("../../../README.md")
        .split_once("### Choose browser colors")
        .expect("theme guide")
        .1
        .split_once("```yaml\n")
        .expect("example theme")
        .1
        .split_once("```")
        .expect("end of theme example")
        .0;
    fs::write(themes.join("catppuccin.yaml"), example)?;
    let user_config = user.join("config.yaml");
    fs::write(&user_config, "schema: 1\ntheme: daylight\n")?;
    let daylight = themes.join("daylight.yaml");
    let local = root.join(".ardent/themes");
    fs::create_dir(&local)?;
    fs::write(local.join("daylight.yaml"), example)?;

    let (master, slave) = pty::open_terminal(24)?;
    pty::resize_to(&slave, 24, 58)?;
    let mut command = pty::ardent_command(env!("CARGO_BIN_EXE_ardent"));
    command.env("XDG_CONFIG_HOME", home.path());
    let mut session = Session::open_command(command, root, &slave, master)?;
    session.wait_for("notes.md")?;
    session.open_selected_file()?;
    session.keys(b"\x1b[C")?;
    session.wait_source_color("> ├─  One", 6, Rgb(0x80, 0xbb, 0xff))?;
    session.keys(b"]")?;
    session.wait_source_color("> └─  Two", 6, Rgb(0x80, 0xbb, 0xff))?;
    session.wait_source_color("# Two", 0, Rgb(0xe6, 0xbb, 0x70))?;

    let lock = File::options()
        .write(true)
        .open(root.join(".ardent/cache/lock"))?;
    lock.lock()?;
    for selector in ["theme:", "theme: [daylight]"] {
        write_config(&format!("{original}\n{selector}\n"))?;
        session.keys(b"\x1b[Z")?;
        session.wait_for("config.yaml")?;
        fs::write(themes.join("catppuccin.yaml"), "schema: 1\n")?;
        thread::sleep(Duration::from_millis(1500));
        session.keys(b"\x1b[Z")?;
        session.wait_source_color("> └─  Two", 6, Rgb(0x80, 0xbb, 0xff))?;
        fs::write(themes.join("catppuccin.yaml"), example)?;
        write_config(&format!("{original}\ntheme: catppuccin\n"))?;
        session.keys(b"\x1b[Z")?;
        session.wait_screen(&["notes.md"], &["config.yaml"])?;
        session.keys(b"\x1b[Z")?;
        session.wait_source_color("# Two", 0, Rgb(0xe6, 0xbb, 0x70))?;
    }

    // Only the checkout has daylight. Keep showing the previous colors until it is installed globally.
    write_config(&original)?;
    session.keys(b"\x1b[Z")?;
    session.wait_for("daylight.yaml")?;
    session.keys(b"\x1b[Z")?;
    session.wait_source_color("# Two", 0, Rgb(0xe6, 0xbb, 0x70))?;
    fs::write(&daylight, "schema: 1\nsource: {heading: '#123456'}")?;
    session.wait_source_color("# Two", 0, Rgb(0x12, 0x34, 0x56))?;
    session.wait_source_color("> └─  Two", 6, Idx(6))?;

    fs::write(&user_config, "schema: 1\ntheme: catppuccin\n")?;
    session.wait_source_color("# Two", 0, Rgb(0xe6, 0xbb, 0x70))?;
    fs::write(&user_config, "schema: 1\ntheme: daylight\n")?;
    session.wait_source_color("# Two", 0, Rgb(0x12, 0x34, 0x56))?;
    fs::write(root.join("pending.md"), "# Pending\n")?;
    fs::write(&daylight, "schema: 1\nsource: {comment: '#GG1020'}")?;
    session.keys(b"\x1b[Z")?;
    session.wait_for("#GG1020")?;
    session.keys(b"\x1b[Z")?;
    session.wait_source_color("# Two", 0, Rgb(0x12, 0x34, 0x56))?;
    let replacement = themes.join("replacement");
    fs::write(&replacement, "schema: 1\nsource: {heading: '#102030'}")?;
    fs::rename(replacement, &daylight)?;
    session.wait_source_color("# Two", 0, Rgb(0x10, 0x20, 0x30))?;
    drop(lock);
    fs::remove_file(&daylight)?;
    session.keys(b"\x1b[Z")?;
    session.wait_screen(&["daylight.yaml"], &["#GG1020"])?;
    fs::remove_file(user_config)?;
    session.wait_screen(&["notes.md"], &["daylight.yaml"])?;
    session.keys(b"\x1b[Z")?;
    session.wait_source_color("# Two", 0, Idx(3))?;
    session.wait_source_color("> └─  Two", 6, Idx(6))?;
    session.keys(b"q")?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn an_unsupported_config_schema_ends_a_live_browser() -> io::Result<()> {
    let project = common::temp_dir()?;
    let dir = project.path().join(".ardent");
    fs::create_dir(&dir)?;
    let config = dir.join("config.yaml");
    fs::write(&config, "schema: 1\n")?;
    let (master, slave) = pty::open_terminal(24)?;
    pty::resize_to(&slave, 24, 58)?;
    let mut session = Session::open(project.path(), &slave, master)?;
    session.wait_for("No tracked source files")?;
    fs::write(
        &config,
        "schema: 1\nformats: {html: {}}\ntheme: [daylight]\n",
    )?;
    session.wait_screen(&["config.yaml", "has no plugin"], &[])?;
    fs::write(&config, "schema: 3\n")?;
    session.wait_restored()?;
    assert!(!session.child.wait()?.success());
    Ok(())
}

#[test]
fn refreshes_when_user_format_patterns_change_outside_the_project() -> io::Result<()> {
    let project = common::temp_dir()?;
    let home = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown"])?;
    fs::write(root.join("first.md"), "# First\n")?;
    fs::write(root.join("second.txt"), "# Second\n")?;
    let (master, slave) = pty::open_terminal(24)?;
    let mut command = pty::ardent_command(env!("CARGO_BIN_EXE_ardent"));
    command.env("XDG_CONFIG_HOME", home.path());
    let mut session = Session::open_command(command, root, &slave, master)?;
    session.wait_screen(&["first.md"], &["second.txt"])?;
    let settings = home.path().join("ardent/config.yaml");
    fs::create_dir(home.path().join("ardent"))?;
    fs::write(
        &settings,
        "schema: 1\nformats: {markdown: {files: ['*.txt']}}\n",
    )?;
    session.wait_screen(&["second.txt"], &["first.md"])?;
    fs::remove_file(settings)?;
    let screen = session.wait_screen(&["first.md"], &["second.txt"])?;
    session.keys(b"q")?;
    let status = session.child.wait()?;
    assert!(status.success(), "{status}\n{screen}");
    Ok(())
}

#[test]
fn discovers_an_enabled_plugin_installed_while_browsing() -> io::Result<()> {
    let release = release::stage_release()?;
    let home = tempfile::tempdir_in(release.path())?;
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &[])?;
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nformats: {markdown: {}}\n",
    )?;
    fs::write(root.join("notes.md"), "# Notes\n")?;
    let packages = home.path().join("ardent/plugins");
    let (master, slave) = pty::open_terminal(24)?;
    let mut command = pty::ardent_command(release.executable());
    command.env("XDG_CONFIG_HOME", home.path());
    let mut session = Session::open_command(command, root, &slave, master)?;
    session.wait_screen(&["no plugin"], &["notes.md"])?;
    fs::create_dir_all(&packages)?;
    fs::rename(
        release.path().join("plugins/markdown"),
        packages.join("markdown"),
    )?;
    session.wait_screen(&["notes.md"], &["no plugin"])?;
    let package = packages.join("markdown");
    for input in ["plugin.yaml", "format.wasm"] {
        let input = package.join(input);
        let original = fs::read(&input)?;
        fs::write(&input, b"unfinished")?;
        session.wait_screen(&["No tracked source files"], &["notes.md"])?;
        fs::write(input, original)?;
        session.wait_screen(&["notes.md"], &["No tracked source files"])?;
    }
    fs::rename(
        packages.join("markdown"),
        release.path().join("plugins/markdown"),
    )?;
    session.wait_screen(&["no plugin"], &["notes.md"])?;
    session.keys(b"q")?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn notices_a_rebuilt_component_and_clears_after_external_update() -> io::Result<()> {
    let release = release::stage_release()?;
    for args in [vec![], vec!["browse"]] {
        let project = common::temp_dir()?;
        let root = project.path();
        common::create_project(root, &["markdown", "rust"])?;
        if !args.is_empty() {
            fs::write(
                root.join(".ardent/config.yaml"),
                "schema: 1\nformats: {rust: {}}\n",
            )?;
        }
        fs::write(root.join("notes.rs"), "fn notes() {}\n")?;
        // A custom section changes the bytes without changing the scanner or its manifest version.
        fs::OpenOptions::new()
            .append(true)
            .open(root.join(".ardent/plugins/markdown/format.wasm"))?
            .write_all(&[0, 1, 0])?;
        let synced = common::ardent_command(release.executable())
            .arg("sync")
            .current_dir(root)
            .output()?;
        assert!(
            synced.status.success(),
            "{}",
            String::from_utf8_lossy(&synced.stderr)
        );
        let (master, slave) = pty::open_terminal(16)?;
        let mut command = pty::ardent_command(release.executable());
        command.args(args);
        let mut session = Session::open_command(command, root, &slave, master)?;
        session.wait_for("Plugin updates: markdown. Run ardent update")?;
        session.resize(&slave, 16, 30)?;
        session.wait_screen(&["ardent update"], &["q quit"])?;
        session.keys(b"\r")?;
        session.wait_for("fn notes()")?;
        session.resize(&slave, 16, 80)?;
        session.wait_screen(
            &["fn notes()", "Plugin updates: markdown. Run ardent update"],
            &[],
        )?;
        let updated = common::ardent_command(release.executable())
            .arg("update")
            .current_dir(root)
            .output()?;
        assert!(
            updated.status.success(),
            "{}",
            String::from_utf8_lossy(&updated.stderr)
        );
        session.wait_screen(&["fn notes()"], &["Plugin updates", "ardent update"])?;
        session.keys(b"q")?;
        assert!(session.child.wait()?.success());
    }
    Ok(())
}

#[test]
fn shows_available_updates_alongside_a_bundle_error() -> io::Result<()> {
    let project = common::temp_dir()?;
    let release = release::stage_release()?;
    let root = project.path();
    common::create_project(root, &["markdown", "rust"])?;
    fs::write(release.path().join("plugins/markdown/guide"), "new")?;
    fs::remove_file(release.path().join("plugins/rust/README.md"))?;
    let (master, slave) = pty::open_terminal(24)?;
    let mut session = Session::open_command(
        pty::ardent_command(release.executable()),
        root,
        &slave,
        master,
    )?;
    session.wait_screen(
        &[
            "Plugin updates: markdown. Run ardent update",
            "cannot update rust",
        ],
        &[],
    )?;
    session.keys(b"q")?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn browses_from_a_subdirectory_and_refreshes_while_open() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown", "rust"])?;
    let docs = root.join("docs");
    fs::create_dir(&docs)?;
    let markdown = root.join("a.md");
    let rust = docs.join("z.rs");
    let lines: Vec<_> = (0..35).map(|n| format!("source-line-{n:02}")).collect();
    let source = format!(
        "# Intro\n\nfirst passage\x1b[31m\n\n# Next\n\n{}\n",
        lines.join("\n")
    );
    fs::write(&markdown, &source)?;
    fs::write(&rust, "fn incomplete(")?;
    fs::write(root.join(".gitignore"), "skip.md\n")?;
    fs::write(root.join("skip.md"), "# Ignored\n")?;

    let (master, slave) = pty::open_terminal(12)?;
    let original = termios::tcgetattr(&slave)?.local_modes;
    let mut session = Session::open(&docs, &slave, master)?;
    session.wait_screen(&["Explorer", "docs/", "a.md"], &["! z.rs", "skip.md"])?;
    session.keys(b" ")?;
    session.wait_screen(&["docs/", "! z.rs", "a.md"], &["skip.md"])?;
    session.keys(b"jj\r")?;
    session.wait_for("# Intro")?;
    session.keys(b"\x1b[C\x1b[C\x1b[C")?;
    session.wait_for("> │ └─  paragraph")?;
    fs::write(&markdown, source.replace("first passage", "edited passage"))?;
    let edited = session.wait_for("edited passage")?;
    // A terminal would consume "[31m" if the source's escape byte reached the output.
    assert!(
        edited.contains("> │ └─  paragraph") && edited.contains("[31m"),
        "{edited}"
    );
    assert!(!edited.contains("source-line-00"));
    session.keys(b"\x1b[D]")?;
    let heading = session.wait_for("> └─+ Next")?;
    assert!(!heading.contains("source-line-02"));
    session.keys(b"\x1b[6~")?;
    session.wait_for("source-line-02")?;
    session.keys(b"\x1b")?;
    session.wait_screen(&["Explorer"], &["source-line-02"])?;
    session.keys(b"k\r")?;
    session.wait_for("syntax error")?;
    fs::write(&rust, "fn healthy() {}\n")?;
    session.wait_for("fn healthy() {}")?;
    session.keys(b"\x1b[C")?;
    session.wait_for("> └─  fn healthy")?;
    fs::write(&rust, "fn healthy(")?;
    let broken = session.wait_for("syntax error")?;
    assert!(!broken.contains("fn healthy() {}"), "{broken}");
    fs::write(&rust, "fn first() {}\nfn healthy() {}\n")?;
    let repaired = session.wait_for("> └─  fn healthy")?;
    assert!(
        repaired.contains("fn healthy() {}") && !repaired.contains("fn first() {}"),
        "{repaired}"
    );
    fs::remove_file(&rust)?;
    session.wait_screen(&["Explorer", "a.md"], &["z.rs", "fn healthy"])?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    assert_eq!(termios::tcgetattr(&slave)?.local_modes, original);
    Ok(())
}

#[test]
fn keeps_the_directory_explorer_beside_the_open_outline() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown"])?;
    let guide = root.join("docs/guide");
    fs::create_dir_all(&guide)?;
    fs::write(guide.join("alpha.md"), "# First passage\n")?;
    fs::write(root.join("beta.md"), "# Second passage\n")?;
    let (master, slave) = pty::open_terminal(18)?;
    let mut session = Session::open(root, &slave, master)?;

    session.wait_screen(&["Explorer", "docs/", "beta.md"], &["guide/", "alpha.md"])?;
    session.keys(b"ljl")?;
    session.wait_screen(&["docs/", "guide/", "alpha.md", "beta.md"], &[])?;
    session.keys(b"z")?;
    session.wait_screen(&["docs/", "beta.md"], &["guide/", "alpha.md"])?;
    // Both branches start closed again after z.
    session.keys(b"ljlj\r")?;
    let opened = session.wait_screen(
        &[
            "Explorer",
            "Outline",
            "Source",
            "docs/guide/alpha.md",
            "# First passage",
            "beta.md",
        ],
        &[],
    )?;
    assert!(
        opened
            .lines()
            .any(|line| line.contains("Explorer") && line.contains("Outline")),
        "{opened}"
    );

    // With focus in the explorer, move to beta.md and refresh the project without replacing the document.
    session.keys(b"\x1b[Zj")?;
    fs::write(root.join("z.md"), "# New file\n")?;
    session.wait_screen(&["z.md", "# First passage"], &["# Second passage"])?;
    session.resize(&slave, 12, 32)?;
    session.wait_screen(&["Explorer", "beta.md"], &["# First passage"])?;
    session.keys(b"\x1b[Z")?;
    session.wait_screen(&["Outline", "Source", "# First passage"], &["beta.md"])?;
    session.keys(b"\x1b[Z\r")?;
    session.wait_screen(
        &["Outline", "Source", "# Second passage"],
        &["# First passage"],
    )?;
    session.resize(&slave, 18, 80)?;
    session.wait_screen(&["Explorer", "docs/", "Outline", "# Second passage"], &[])?;
    session.keys(b"\x1b")?;
    session.wait_screen(&["Explorer", "beta.md"], &["# Second passage"])?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn browser_can_quit_while_initial_sync_waits_for_the_project_lock() -> io::Result<()> {
    let project = common::temp_dir()?;
    common::create_project(project.path(), &[])?;
    let dir = project.path().join(".ardent/cache");
    fs::create_dir_all(&dir)?;
    let lock = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("lock"))?;
    lock.lock()?;
    let (master, slave) = pty::open_terminal(12)?;
    let mut session = Session::open(project.path(), &slave, master)?;
    session.wait_for("Finding project files")?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn single_file_quits_after_navigation_while_waiting_for_user_plugins() -> io::Result<()> {
    quit_during_plugin_update(&["browse", "notes.md"], "Loading", b"jq")
}

#[test]
fn browser_can_quit_while_initial_sync_waits_for_user_plugins() -> io::Result<()> {
    quit_during_plugin_update(&[], "Finding project files", b"q")
}

fn quit_during_plugin_update(args: &[&str], status: &str, keys: &[u8]) -> io::Result<()> {
    let dir = common::temp_dir()?;
    let home = common::temp_dir()?;
    common::create_project(dir.path(), &["markdown"])?;
    fs::write(dir.path().join("notes.md"), "# Heading\n")?;
    let user = home.path().join("ardent");
    fs::create_dir(&user)?;
    fs::rename(dir.path().join(".ardent/plugins"), user.join("plugins"))?;
    let lock = File::create(user.join("plugins.lock"))?;
    lock.lock()?;
    let (master, slave) = pty::open_terminal(24)?;
    let mut command = pty::ardent_command(env!("CARGO_BIN_EXE_ardent"));
    command.env("XDG_CONFIG_HOME", home.path()).args(args);
    let mut session = Session::open_command(command, dir.path(), &slave, master)?;
    session.wait_for(status)?;
    session.keys(keys)?;
    session.wait_restored()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while session.child.try_wait()?.is_none() {
        assert!(Instant::now() < deadline, "still waiting for plugins.lock");
        thread::sleep(Duration::from_millis(15));
    }
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn terminal_disconnect_exits_an_idle_browser() -> io::Result<()> {
    let project = common::temp_dir()?;
    common::create_project(project.path(), &[])?;
    let (master, slave) = pty::open_terminal(12)?;
    let mut session = Session::open(project.path(), &slave, master)?;
    session.wait_for("No tracked source files")?;
    drop(std::mem::replace(
        &mut session.master,
        File::open("/dev/null")?,
    ));
    let deadline = Instant::now() + Duration::from_secs(3);
    while session.child.try_wait()?.is_none() {
        if Instant::now() >= deadline {
            return Err(io::Error::other("browser survived terminal disconnect"));
        }
        thread::sleep(Duration::from_millis(15));
    }
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn terminal_disconnect_on_output_restores_the_input_mode() -> io::Result<()> {
    let project = common::temp_dir()?;
    common::create_project(project.path(), &[])?;
    let (mut input, stdin) = pty::open_terminal(12)?;
    let (output, stdout) = pty::open_terminal(12)?;
    let original = termios::tcgetattr(&stdin)?.local_modes;
    let mut terminal = Parser::default();
    set_terminal_size(&mut terminal, &stdout)?;
    let child = pty::ardent_command(env!("CARGO_BIN_EXE_ardent"))
        .current_dir(project.path())
        .stdin(stdin.try_clone()?)
        .stdout(stdout)
        .stderr(std::process::Stdio::null())
        .spawn()?;
    let mut session = Session {
        child,
        master: output,
        terminal,
    };
    session.wait_for("No tracked source files")?;
    assert_ne!(termios::tcgetattr(&stdin)?.local_modes, original);
    drop(std::mem::replace(
        &mut session.master,
        File::open("/dev/null")?,
    ));
    input.write_all(b"q")?;
    let deadline = Instant::now() + Duration::from_secs(3);
    while session.child.try_wait()?.is_none() {
        if Instant::now() >= deadline {
            return Err(io::Error::other("browser survived output failure"));
        }
        thread::sleep(Duration::from_millis(15));
    }
    assert!(!session.child.wait()?.success());
    assert_eq!(termios::tcgetattr(&stdin)?.local_modes, original);
    Ok(())
}

#[test]
fn interruption_restores_an_empty_browser() -> io::Result<()> {
    let project = common::temp_dir()?;
    common::create_project(project.path(), &[])?;
    let (master, slave) = pty::open_terminal(12)?;
    let original = termios::tcgetattr(&slave)?.local_modes;
    let mut session = Session::open(project.path(), &slave, master)?;
    session.wait_for("No tracked source files")?;
    session.signal(Signal::TERM)?;
    session.wait_restored()?;
    assert_eq!(session.child.wait()?.signal(), Some(Signal::TERM.as_raw()));
    assert_eq!(termios::tcgetattr(&slave)?.local_modes, original);
    Ok(())
}

#[test]
fn quit_during_refresh_restores_terminal_before_the_sync_lock_is_released() -> io::Result<()> {
    let project = common::temp_dir()?;
    let dir = project.path();
    common::create_project(dir, &["markdown"])?;
    fs::write(dir.join("notes.md"), "# First\n")?;
    let (master, slave) = pty::open_terminal(12)?;
    let original = termios::tcgetattr(&slave)?.local_modes;
    let mut session = Session::open(dir, &slave, master)?;
    session.wait_for("Explorer")?;
    fs::write(dir.join("watch-ready.md"), "# Ready\n")?;
    session.wait_for("watch-ready.md")?;
    let lock = File::options()
        .write(true)
        .open(dir.join(".ardent/cache/lock"))?;
    lock.lock()?;
    fs::write(dir.join("notes.md"), "# Second\n")?;
    // Allow the polling backend's one-second interval and the event batch deadline to elapse.
    thread::sleep(Duration::from_secs(2));
    session.keys(b"j\r")?;
    session.wait_for("# Ready")?;
    session.resize(&slave, 18, 85)?;
    session.wait_for("# Ready")?;
    session.keys(b"q")?;
    session.wait_restored()?;
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(status) = session.child.try_wait()? {
            assert!(status.success(), "{status}");
            break;
        }
        if Instant::now() >= deadline {
            return Err(io::Error::other("quit waited on the sync lock"));
        }
        thread::sleep(Duration::from_millis(15));
    }
    assert_eq!(termios::tcgetattr(&slave)?.local_modes, original);
    Ok(())
}

#[test]
fn healthy_file_refreshes_with_an_unreadable_ignored_directory() -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown"])?;
    fs::write(root.join(".gitignore"), "private/\n")?;
    let private = root.join("private");
    fs::create_dir(&private)?;
    fs::set_permissions(&private, fs::Permissions::from_mode(0o000))?;
    let notes = root.join("notes.md");
    fs::write(&notes, "# Before\n")?;
    let (master, slave) = pty::open_terminal(12)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("notes.md")?;
    session.keys(b"\r")?;
    session.wait_for("# Before")?;
    fs::write(notes, "# After\n")?;
    session.wait_for("# After")?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    fs::set_permissions(private, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

#[test]
fn losing_a_nested_project_never_syncs_the_enclosing_project() -> io::Result<()> {
    let project = common::temp_dir()?;
    let outer = project.path();
    let inner = outer.join("nested");
    fs::create_dir(&inner)?;
    for root in [inner.as_path(), outer] {
        common::create_project(root, &["markdown"])?;
    }
    fs::write(outer.join("parent.md"), "# Parent\n")?;
    let (master, slave) = pty::open_terminal(12)?;
    let mut session = Session::open(&inner, &slave, master)?;
    session.wait_for("No tracked source files")?;
    fs::rename(inner.join(".ardent"), outer.join("moved-inner"))?;
    session.wait_restored()?;
    assert!(!session.child.wait()?.success());
    assert!(!outer.join(".ardent/cache").exists());
    Ok(())
}

#[test]
fn rechecks_an_open_file_when_a_restore_preserves_its_stamp() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown"])?;
    let notes = root.join("notes.md");
    fs::write(&notes, "# First\n")?;
    let time = File::open(&notes)?.metadata()?.modified()?;
    let (master, slave) = pty::open_terminal(12)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("notes.md")?;
    session.keys(b"\r")?;
    session.wait_for("# First")?;
    let replacement = root.join("replacement");
    fs::write(&replacement, "# Other\n")?;
    File::options()
        .write(true)
        .open(&replacement)?
        .set_modified(time)?;
    fs::rename(replacement, notes)?;
    session.wait_for("# Other")?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn restoring_read_permission_recovers_without_another_edit() -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown"])?;
    let notes = root.join("private.md");
    fs::write(&notes, "# Readable\n")?;
    fs::set_permissions(&notes, fs::Permissions::from_mode(0o000))?;
    if File::open(&notes).is_ok() {
        return Ok(()); // A privileged process can read a mode-000 file.
    }
    let (master, slave) = pty::open_terminal(12)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("private.md")?;
    session.keys(b"\r")?;
    session.wait_for("Permission denied")?;
    fs::set_permissions(&notes, fs::Permissions::from_mode(0o600))?;
    session.wait_for("# Readable")?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn repairs_an_open_syntax_error_without_a_size_or_mtime_change() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["rust"])?;
    let source = root.join("notes.rs");
    fs::write(&source, "fn item(  \n")?;
    let time = source.metadata()?.modified()?;
    let (master, slave) = pty::open_terminal(12)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("notes.rs")?;
    session.keys(b"\r")?;
    session.wait_for("syntax error")?;
    fs::write(&source, "fn item(){}")?;
    File::options()
        .write(true)
        .open(&source)?
        .set_modified(time)?;
    session.wait_for("fn item(){}")?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn help_lists_commands_outside_a_project() -> io::Result<()> {
    let dir = common::temp_dir()?;
    let output = common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
        .current_dir(dir.path())
        .arg("--help")
        .output()?;
    assert!(output.status.success());
    let help = String::from_utf8_lossy(&output.stdout);
    for command in ["init", "sync", "browse"] {
        assert!(
            help.lines()
                .any(|line| line.split_whitespace().next() == Some(command)),
            "{help}"
        );
    }
    Ok(())
}

#[test]
fn cycles_and_edits_settings() -> io::Result<()> {
    let workspace = common::temp_dir()?;
    let personal = common::temp_dir()?;
    let root = workspace.path();
    common::create_project(root, &["markdown"])?;
    let project_path = root.join(".ardent/config.yaml");
    let project_yaml = concat!(
        "schema: 1\nformats:\n  markdown:\n    files: ['unused', '*.md'] # keep\n",
        "tag-definitions:\n  base:\n    properties: {caption: string}\n",
        "    computed: {base.caption: !template hello}\n",
    );
    fs::write(&project_path, project_yaml)?;
    fs::write(root.join("caller.md"), "# Caller\n")?;
    let user_dir = personal.path().join("ardent");
    let user_path = user_dir.join("config.yaml");
    let mut command = pty::ardent_command(env!("CARGO_BIN_EXE_ardent"));
    command.env("XDG_CONFIG_HOME", personal.path());
    let (master, slave) = pty::open_terminal(42)?;
    let mut session = Session::open_command(command, root, &slave, master)?;
    session.wait_for("caller.md")?;
    session.open_selected_file()?;
    // Navigation belongs to the source before S, and to settings afterwards.
    session.keys(b"jSj")?;
    session.wait_screen(
        &[
            "Project Settings",
            "│  + system",
            "│> + markdown",
            "Explorer",
            "caller.md",
        ],
        &[],
    )?;
    fs::write(root.join("next.md"), "# Switched file\n")?;
    session.wait_screen(&["Project Settings", "Explorer", "next.md"], &[])?;
    session.keys(b"ljlj")?;
    session.wait_for("└─- files")?;
    session.keys(b"p")?;
    session.wait_screen(
        &[
            "properties",
            "content: unused",
            "edit-action: @set-property",
        ],
        &[],
    )?;
    session.keys(b"qe")?;
    session.wait_for("Editing")?;
    session.keys(b"x\r")?;
    session.wait_until("save the real project pattern", |_| {
        fs::read_to_string(&project_path)
            .is_ok_and(|s| s == project_yaml.replace("unused", "unusedx"))
    })?;
    session.wait_screen(&["unusedx"], &["Saving", "Editing"])?;
    session.keys(b"S")?;
    session.wait_screen(
        &["User Settings", "config.yaml", "Explorer", "next.md"],
        &["markdown"],
    )?;
    assert!(!user_path.exists());
    session.keys(b"S")?;
    session.wait_for("Outline  caller.md")?;
    session.keys(b"p")?;
    session.wait_for("Caller properties")?;
    session.keys(b"q")?;

    fs::create_dir_all(&user_dir)?;
    let user_yaml = "schema: 1\nbrowser: {dropdown_visible_rows: 3} # personal\n";
    fs::write(&user_path, user_yaml)?;
    session.keys(b"SS")?;
    session.wait_screen(
        &["User Settings", "│> + system", "Explorer", "caller.md"],
        &["markdown"],
    )?;
    session.keys(b"ljjlj")?;
    session.wait_for(">   └─  dropdown_visible_rows")?;
    session.keys(b"e")?;
    session.wait_for("Editing")?;
    session.keys(b"\x7f0\r")?;
    session.wait_for("Editing")?;
    session.wait_for("invalid")?;
    assert_eq!(fs::read_to_string(&user_path)?, user_yaml);
    session.keys(b"\x7f4\r")?;
    session.wait_until("save a valid user preference", |_| {
        fs::read_to_string(&user_path).is_ok_and(|s| s == user_yaml.replace(": 3", ": 4"))
    })?;
    session.wait_screen(
        &["dropdown_visible_rows: 4"],
        &["Editing", "Saving", "properties"],
    )?;
    session.keys(b"\x1b")?;
    session.wait_for("Outline  caller.md")?;
    assert!(!user_dir.join(".ardent").exists());
    session.keys(b"S")?;
    session.wait_for("Project Settings")?;
    session.keys(b"\x1b[Z")?;
    session.wait_focused_pane("Explorer")?;
    session.keys(b"j\r")?;
    session.wait_screen(
        &["Outline  next.md", "Switched file", "Explorer"],
        &["Project Settings"],
    )?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn edits_a_yaml_scalar_from_the_outline_and_property_inspector() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["yaml"])?;
    let path = root.join("settings.yaml");
    fs::write(&path, "port: 8080 # endpoint\nservices: []\n")?;
    let (master, slave) = pty::open_terminal(42)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("settings.yaml")?;
    session.open_selected_file()?;
    session.keys(b"je")?;
    session.wait_for("Editing")?;
    session.keys(b"\x7f\x7f\x7f\x7f9090\r")?;
    session.wait_until("save the selected YAML scalar", |_| {
        fs::read_to_string(&path).is_ok_and(|s| s == "port: 9090 # endpoint\nservices: []\n")
    })?;
    session.wait_screen(&["port: 9090"], &["Editing", "Saving…"])?;
    session.keys(b"p")?;
    session.wait_screen(
        &[
            "port properties",
            "edit-action: @set-property system.node.content",
        ],
        &[],
    )?;
    session.select_lower_property_row("> ▸ base:", "⚬ content: 9090")?;
    session.keys(b"e")?;
    session.wait_for("Editing")?;
    session.keys(b"\x7f\x7f\x7f\x7f8081\r")?;
    session.wait_until("save the YAML content property", |_| {
        fs::read_to_string(&path).is_ok_and(|s| s == "port: 8081 # endpoint\nservices: []\n")
    })?;
    session.wait_screen(
        &["port properties", "content: 8081"],
        &["Editing", "Saving…"],
    )?;
    session.keys(b"qjep")?;
    session.wait_screen(
        &["services properties", "edit-action:"],
        &["edit-action: @", "Editing"],
    )?;
    session.keys(b"qq")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn edits_range_fields_and_inspects_the_source_span() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown"])?;
    fs::write(
        root.join("notes.md"),
        include_str!("../../../examples/notes.md"),
    )?;
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  review:\n    properties: {foo: range}\n",
    )?;
    let dir = root.join(".ardent/views/notes.md");
    fs::create_dir_all(&dir)?;
    let tags = dir.join("@tags.yaml");
    fs::write(
        &tags,
        "schema: 1\nentries:\n  - id: 8m2tw4g6kp\n    anchor: {path: 'notes.md#list.1/item.2', fingerprint: 9b9ce72d777f1219, status: confirmed}\n    fields: {tags: [review], review.foo: 12..27}\n",
    )?;
    let (master, slave) = pty::open_terminal(48)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("notes.md")?;
    session.open_selected_file()?;
    session.keys(b"\x1b[C\x1b[C\x1b[C\x1b[Bp")?;
    session.wait_for("item.2 properties")?;
    session.select_lower_property_row("▸ base:", "▸ source-range:")?;
    session.keys(b"p")?;
    session.wait_screen(&["type: Range", "formula: sourceRange(node)"], &[])?;
    session.keys(b"\x1b")?;
    session.wait_selected_property("▸ source-range:")?;
    session.keys(b"elj")?;
    session.wait_selected_property("⚬ start:")?;
    session.keys(b"ej")?;
    session.wait_selected_property("⚬ end:")?;
    session.select_lower_property_row("⚬ end:", "▸ foo: 12..27")?;
    session.keys(b"elj")?;
    session.wait_selected_property("⚬ start: 12")?;
    session.keys(b"e\x1b[F\x7f\x7f40\t\x1b[F\x7f\x7f50\r")?;
    session.wait_until("save both range fields", |_| {
        fs::read_to_string(&tags).is_ok_and(|text| text.contains("review.foo: 40..50"))
    })?;
    session.wait_for("foo: 40..50")?;
    session.keys(b"\x03")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn markdown_checklist_progress_refreshes_in_the_shift_log_outline() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown"])?;
    let source = include_str!("../../../examples/markdown/shift-log.md");
    let path = root.join("shift-log.md");
    fs::write(&path, source)?;
    let (master, slave) = pty::open_terminal(48)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("shift-log.md")?;
    session.open_selected_file()?;
    session.keys(b"jp")?;
    session.select_lower_property_row("▸ base:", "⚬ level*: 1")?;
    session.keys(b"p")?;
    session.wait_for("formula: markdown.headingLevel(node)")?;
    session.keys(b"qk")?;
    // Open the title, skip the folded morning shift, then open the evening's east ladder.
    session.keys(b"\x1b[C\x1b[C\x1b[Cj\x1b[C\x1b[C\x1b[C\x1b[C")?;
    session.wait_screen(&["Evening shift", "East ladder", "list [2/3]"], &[])?;
    fs::write(path, source.replace("- [ ] Copy", "- [x] Copy"))?;
    session.wait_screen(
        &["Evening shift", "East ladder", "list [3/3]"],
        &["list [2/3]"],
    )?;
    session.keys(b"p")?;
    let template_row = "⚬ label: $label [${checked-count}/${item-count}]";
    session.wait_for("⚬ label: list [3/3]")?;
    session.select_lower_property_row("▸ base:", template_row)?;
    session.keys(b"k")?;
    session.wait_for("⚬ label: list [3/3]")?;
    session.keys(b"j")?;
    session.wait_selected_property(template_row)?;
    session.keys(b"p")?;
    session.wait_screen(
        &["base: #system.property", "formula:", "type: String"],
        &["template:"],
    )?;
    session.keys(b"\x03")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn numbers_list_items_within_each_list_and_previews_the_selection() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown"])?;
    fs::write(
        root.join("steps.md"),
        "- First step\n  - Only child\n- Last step\n",
    )?;
    let (master, slave) = pty::open_terminal(24)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("steps.md")?;
    session.open_selected_file()?;
    session.keys(b"\x1b[C\x1b[C")?;
    session.wait_screen(&["item.1", "item.2"], &[])?;
    // Enter the first item, expand it, enter its list, expand, then select the lone child.
    session.keys(b"\x1b[C\x1b[C\x1b[C\x1b[C\x1b[C")?;
    session.wait_until(
        "select the lone child and display only its source",
        |screen| {
            let text = screen.contents();
            ["- Only child", "item.1", "item.2"]
                .iter()
                .all(|s| text.contains(s))
                && !text.contains("- First step")
                && !text.contains("- Last step")
                && text.lines().any(|row| {
                    row.contains('>') && row.trim_end_matches('│').trim_end().ends_with(" item.1")
                })
        },
    )?;
    session.keys(b"p")?;
    session.select_lower_property_row("▸ base:", "⚬ index: 1")?;
    session.keys(b"p")?;
    session.wait_for("formula: listPosition(node)")?;
    session.keys(b"q")?;
    session.keys(b"\x1b[D\x1b[D")?;
    session.wait_until("fold the singleton list", |screen| {
        let text = screen.contents();
        text.matches("item.1").count() == 1 && text.contains("item.2")
    })?;
    session.keys(b"\x1b[C\x1b[C")?;
    session.wait_until("recover the same index after unfolding", |screen| {
        let text = screen.contents();
        text.matches("item.1").count() == 2 && text.contains("- Only child")
    })?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn redirected_browse_rejects_the_terminal_before_creating_a_cache() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown"])?;
    fs::write(root.join("notes.md"), "# Hello\n")?;
    let output = common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
        .current_dir(root)
        .arg("browse")
        .output()?;
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("requires an interactive terminal"));
    assert!(!root.join(".ardent/cache").exists());
    Ok(())
}

#[test]
fn conflicting_personal_bindings_leave_the_narrow_browser_usable() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown"])?;
    fs::write(root.join("notes.md"), "# Notes\n")?;
    let user = common::temp_dir()?;
    fs::create_dir(user.path().join("ardent"))?;
    fs::write(
        user.path().join("ardent/config.yaml"),
        "schema: 1\nbrowser: {keymap: {focus: {source: Ctrl+h}}}\n",
    )?;
    let (master, slave) = pty::open_terminal(20)?;
    pty::resize_to(&slave, 20, 50)?;
    let mut command = pty::ardent_command(env!("CARGO_BIN_EXE_ardent"));
    command.env("XDG_CONFIG_HOME", user.path());
    let mut session = Session::open_command(command, root, &slave, master)?;
    session.wait_for("notes.md")?;
    session.wait_status_text("Ctrl+h conflicts in outline: focus.explorer and focus.source")?;
    session.open_selected_file()?;
    session.keys(b"\x0a")?;
    session.wait_focused_pane("Source")?;
    session.wait_for("# Notes")?;
    session.wait_status_text("Ctrl+h conflicts in outline: focus.explorer and focus.source")?;
    session.keys(b"\x08")?;
    session.wait_screen(&["┌─Explorer", "Ctrl+h", "notes.md"], &["# Notes"])?;
    session.keys(b"q")?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn the_task_plugin_supplies_the_checkbox_tag_and_saves_its_first_deadline() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown", "markdown-task"])?;
    let config = root.join(".ardent/config.yaml");
    fs::write(
        &config,
        "schema: 1\nviews: {markdown-task: {}}\ntag-definitions: {schedule: {tags: [markdown.task]}}\n",
    )?;
    let source = "- [ ] First\n- [x] Second\n";
    fs::write(root.join("C#[notes].md"), source)?;
    let open = || -> io::Result<Session> {
        let (master, slave) = pty::open_terminal(40)?;
        let mut session = Session::open(root, &slave, master)?;
        session.wait_for("C#[notes].md")?;
        session.open_selected_file()?;
        session.keys(b"\x1b[C\x1b[C\x1b[C")?;
        session.wait_for("item.1")?;
        session.keys(b"p")?;
        session.wait_for("base: #markdown.checkbox")?;
        Ok(session)
    };
    let mut session = open()?;
    session.wait_screen(
        &["#markdown.checkbox", "deadline:"],
        &["#markdown.task", "View markdown-task"],
    )?;
    session.keys(b"t")?;
    session.wait_for("tags: [#utils.li, #utils.checkbox, #markdown.task]")?;
    session.keys(b"\x1b")?;
    session.wait_for("item.1 properties")?;
    session.select_lower_property_row("▸ base: #markdown.checkbox", "⚬ deadline:")?;
    session.keys(b"p")?;
    session.wait_for("markdown.task.deadline properties")?;
    session.keys(b">\x1b")?;
    session.wait_selected_property("⚬ deadline:")?;
    let stored = root.join(".ardent/views/C#[notes].md/markdown-task.yaml");
    assert!(!stored.exists());
    session.keys(b">")?;
    session.wait_status_text("No commands available for this property")?;
    session.keys(b"e")?;
    session.wait_status_text("YYYY-MM-DD")?;
    session.keys(b"invalid\r")?;
    session.wait_status_text("Enter a valid date in YYYY-MM-DD format.")?;
    session.keys(b"\x1b")?;
    session.wait_screen(&["> ⚬ deadline:"], &["Editing", "YYYY-MM-DD"])?;
    assert!(!stored.exists());
    session.keys(b"e2028-02-29\r")?;
    session.wait_saved_deadline(&stored, "2028-02-29")?;
    let original = fs::read(&stored)?;
    assert_eq!(fs::read_to_string(root.join("C#[notes].md"))?, source);
    session.keys(b"\x03")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());

    fs::write(&config, "schema: 1\nformats: {markdown: {}}\nviews: {}\n")?;
    let mut disabled = open()?;
    disabled.wait_screen(
        &["base: #markdown.checkbox"],
        &["#markdown.task", "deadline:"],
    )?;
    disabled.keys(b"t")?;
    disabled.wait_screen(
        &["#markdown.checkbox properties"],
        &["#markdown.task", "deadline:"],
    )?;
    assert_eq!(fs::read(&stored)?, original);
    Ok(())
}

#[test]
fn deadline_menu_keeps_the_selected_modal_property_and_its_owner() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["rust", "datetime"])?;
    let source = "fn observe() {}\n";
    fs::write(root.join("lib.rs"), source)?;
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1
formats: {rust: {}}
value_plugins: {datetime: {}}
tag-definitions:
  issue:
    properties: {due: {type: datetime.DateTime, inline: false}}
    fields: {issue.due: '2028-02-28'}
  review:
    properties: {due: {type: datetime.DateTime, inline: false}}
    fields: {review.due: '2029-01-01'}
tag-extensions:
  rust.fn: {tags: [issue, review]}
",
    )?;
    let (master, slave) = pty::open_terminal(60)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("lib.rs")?;
    session.open_selected_file()?;
    session.keys(b"jp")?;
    session.wait_screen(&["fn observe properties", "review.due: 2029-01-01"], &[])?;
    session.select_lower_property_row("▸ base: #rust.fn", "▸ issue.due:")?;
    session.keys(b">prev")?;
    session.wait_screen(&["Previous date", "fn observe properties"], &["Next date"])?;
    session.keys(b"\x1b")?;
    session.wait_screen(&["> ▸ issue.due: 2028-02-28"], &["Filter:"])?;
    session.keys(b">datetime.next\r")?;
    session.wait_screen(
        &["> ▸ issue.due: 2028-02-29", "review.due: 2029-01-01"],
        &["Saving…"],
    )?;
    session.select_lower_property_row("▸ issue.due:", "▸ review.due:")?;
    session.keys(b":>datetime.previousDate\r")?;
    session.wait_screen(
        &["issue.due: 2028-02-29", "> ▸ review.due: 2028-12-31"],
        &["Saving…"],
    )?;
    assert_eq!(fs::read_to_string(root.join("lib.rs"))?, source);
    session.keys(b"\x03")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn deadline_command_yields_to_resize_and_sync_until_review() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown", "markdown-task"])?;
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nformats: {markdown: {}}\nviews: {markdown-task: {}}\n",
    )?;
    fs::write(
        root.join(".ardent/plugins/datetime/value.wasm"),
        include_bytes!("../../ardent-format/tests/components/test-command.wasm"),
    )?;
    fs::write(
        root.join("notes.md"),
        include_str!("../../../examples/notes.md"),
    )?;
    let dir = root.join(".ardent/views/notes.md");
    fs::create_dir_all(&dir)?;
    let stored = dir.join("markdown-task.yaml");
    let original = include_str!("../../../examples/.ardent/views/notes.md/markdown-task.yaml");
    fs::write(&stored, original)?;
    let (master, slave) = pty::open_terminal(30)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("notes.md")?;
    session.open_selected_file()?;
    session.keys(b"\x1b[C\x1b[C\x1b[C\x1b[B")?;
    session.wait_for("Send the report")?;
    session.keys(b"\t\x1b[B>datetime.next\r")?;
    session.wait_status_text("Name")?;
    session.resize(&slave, 42, 110)?;
    session.keys(b"Ada")?;
    session.wait_status_text("Ada")?;
    let mut sync = common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
        .arg("sync")
        .current_dir(root)
        .spawn()?;
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(status) = sync.try_wait()? {
            assert!(status.success());
            break;
        }
        if Instant::now() >= until {
            sync.kill()?;
            sync.wait()?;
            return Err(io::Error::other("Waiting guest blocked sync"));
        }
        thread::sleep(Duration::from_millis(20));
    }
    session.keys(b"\r")?;
    session.wait_status_text("Ada: 2026-12-02")?;
    session.keys(b"\r")?;
    session.wait_status_text("Continue?")?;
    session.keys(b"\x19n")?;
    // Only the resumed guest returns this diagnostic on a negative confirmation.
    session.wait_status_text("Cancelled")?;
    assert_eq!(fs::read_to_string(&stored)?, original);
    session.keys(b">\r")?;
    session.wait_status_text("Name")?;
    session.keys(b"Ada\r")?;
    session.wait_status_text("Ada: 2026-12-02")?;
    session.keys(b"\r")?;
    session.wait_status_text("Continue?")?;
    session.keys(b"y")?;
    session.wait_status_text("Review")?;
    assert_eq!(fs::read_to_string(&stored)?, original);
    session.keys(b"\x19n")?;
    session.wait_status_text("Command cancelled")?;
    assert_eq!(fs::read_to_string(&stored)?, original);
    session.keys(b":>previousDate x\r")?;
    session.wait_status_text("Invalid value for days")?;
    assert_eq!(fs::read_to_string(&stored)?, original);
    session.keys(b"\x7f1\r")?;
    session.wait_status_text("Name")?;
    session.keys(b"\x1b")?;
    session.wait_status_text("Command cancelled")?;
    session.keys(b":>previousDate\r")?;
    session.wait_status_text("days (Integer)")?;
    session.keys(b"\x1b")?;
    session.wait_status_text("Command cancelled")?;
    session.keys(b">\x1b[B\r")?;
    session.wait_status_text("days (Integer)")?;
    session.keys(b"1\r")?;
    session.wait_status_text("Name")?;
    session.keys(b"\x1b")?;
    session.wait_status_text("Command cancelled")?;
    assert_eq!(fs::read_to_string(&stored)?, original);
    session.keys(b"\x03")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn edits_an_existing_checkbox_deadline_from_the_outline() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown", "markdown-task"])?;
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nformats: {markdown: {}}\nviews: {markdown-task: {}}\n",
    )?;
    let notes = include_str!("../../../examples/notes.md");
    fs::write(root.join("notes.md"), notes)?;
    let dir = root.join(".ardent/views/notes.md");
    fs::create_dir_all(&dir)?;
    let stored = dir.join("markdown-task.yaml");
    let legacy = include_str!("../../../examples/.ardent/views/notes.md/markdown-task.yaml")
        .replace("2026-12-01", "next Friday");
    fs::write(&stored, &legacy)?;

    let open = || -> io::Result<Session> {
        let (master, slave) = pty::open_terminal(30)?;
        let mut session = Session::open(root, &slave, master)?;
        session.wait_for("notes.md")?;
        session.open_selected_file()?;
        session.keys(b"\x1b[C\x1b[C\x1b[C\x1b[B")?;
        session.wait_for("Send the report")?;
        session.keys(b"\t")?;
        Ok(session)
    };
    let mut session = open()?;
    session.wait_for("deadline: next Friday")?;
    session.keys(b"\x1b[Beq\r")?;
    session.wait_status_text("Enter a valid date in YYYY-MM-DD format.")?;
    assert_eq!(fs::read_to_string(&stored)?, legacy);
    session.keys(b"\x1b")?;
    session.wait_screen(&["deadline: next Friday"], &["YYYY-MM-DD", "Editing"])?;
    session.keys(b"e\x1b[F")?;
    session.keys(&[0x7f; 11])?;
    session.keys(b"2028-02-29\r")?;
    session.wait_saved_deadline(&stored, "2028-02-29")?;
    session.keys(b"\x03")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());

    let mut reopened = open()?;
    reopened.wait_for("deadline: 2028-02-29")?;
    reopened.keys(b"\x1b[B>")?;
    reopened.wait_screen(
        &[
            "Next date      >datetime.nextDate",
            "Previous date  >datetime.previousDate",
        ],
        &[],
    )?;
    reopened.keys(b"jk\r")?;
    reopened.wait_screen(&["Filter: jk", "No matches"], &["Saving…"])?;
    reopened.keys(b"\x1b")?;
    reopened.wait_screen(&["deadline: 2028-02-29"], &["Filter:", "No matches"])?;
    reopened.keys(b">")?;
    reopened.wait_for(">datetime.nextDate")?;
    reopened.keys(b"\x1b[B\r")?;
    reopened.wait_saved_deadline(&stored, "2028-02-28")?;
    reopened.wait_screen(&["deadline: 2028-02-28"], &["Saving…"])?;
    reopened.keys(b">NEXT DATE\r")?;
    reopened.wait_saved_deadline(&stored, "2028-02-29")?;
    reopened.keys(b":>")?;
    let screen = reopened.wait_screen(
        &[
            "Next date      >datetime.nextDate",
            "Previous date  >datetime.previousDate",
            ":>",
        ],
        &[],
    )?;
    let lines: Vec<_> = screen.lines().collect();
    assert!(
        lines
            .windows(2)
            .any(|pair| pair[0].contains(">datetime.previousDate") && pair[1].starts_with(":>")),
        "{screen}"
    );
    reopened.keys(b"datetime.previousDate\r")?;
    reopened.wait_saved_deadline(&stored, "2028-02-28")?;
    reopened.keys(b":>nextDate\r")?;
    reopened.wait_saved_deadline(&stored, "2028-02-29")?;
    reopened.wait_screen(&["deadline: 2028-02-29"], &["Saving…"])?;
    reopened.keys(b"e\x1b[F\x7f8")?;
    reopened.wait_for("deadline: 2028-02-28")?;

    let mut other = open()?;
    other.wait_for("deadline: 2028-02-29")?;
    other.keys(b"\x1b[Be\x1b[F\x7f7\r")?;
    other.wait_saved_deadline(&stored, "2028-02-27")?;
    let committed = fs::read(&stored)?;
    reopened.keys(b"\r")?;
    let screen = reopened.wait_status_text("This property changed or is no longer editable.")?;
    assert!(screen.contains("deadline: 2028-02-28"));
    assert_eq!(fs::read(&stored)?, committed);
    other.keys(b"\x03")?;
    other.wait_restored()?;
    assert!(other.child.wait()?.success());
    let lock = File::options()
        .write(true)
        .open(root.join(".ardent/cache/lock"))?;
    lock.lock()?;
    reopened.keys(b"\r")?;
    reopened.wait_for("Saving…")?;
    reopened.keys(b"\x03")?;
    reopened.wait_restored()?;
    assert!(reopened.child.wait()?.success());
    drop(lock);
    assert_eq!(fs::read(&stored)?, committed);
    assert_eq!(fs::read_to_string(root.join("notes.md"))?, notes);
    Ok(())
}

#[test]
fn edit_the_review_priority_on_the_tagged_example_checkbox() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown", "rust", "yaml", "markdown-task"])?;
    let dir = root.join(".ardent/views/notes.md");
    fs::create_dir_all(&dir)?;
    let tags = dir.join("@tags.yaml");
    let deadline = dir.join("markdown-task.yaml");
    let notes = include_str!("../../../examples/notes.md");
    let original_deadline =
        include_str!("../../../examples/.ardent/views/notes.md/markdown-task.yaml");
    fs::write(
        root.join(".ardent/config.yaml"),
        include_str!("../../../examples/.ardent/config.yaml").replace(
            "    children: [review]\n    properties:",
            "    children: [review]\n    fields: {review.deadline: Friday}\n    properties:\n      deadline: {type: string, inline: true}",
        ),
    )?;
    let mut example = ardent_core::view::ViewFile::from_yaml(include_str!(
        "../../../examples/.ardent/views/notes.md/@tags.yaml"
    ))
    .map_err(io::Error::other)?;
    for (field, value) in [("issue.priority", 3), ("review.priority", 1)] {
        example.entries[0]
            .fields
            .insert(field.into(), ardent_core::view::FieldValue::Integer(value));
    }
    fs::write(&tags, ardent_core::yaml::to_string(&example)?)?;
    fs::write(&deadline, original_deadline)?;
    fs::write(root.join("notes.md"), notes)?;
    let open = || -> io::Result<Session> {
        let (master, slave) = pty::open_terminal(48)?;
        let mut session = Session::open(root, &slave, master)?;
        session.wait_for("notes.md")?;
        session.open_selected_file()?;
        session.keys(b"\x1b[C\x1b[C\x1b[C\x1b[B")?;
        session.wait_screen(
            &["item.2 #urgent #review", "Send the report"],
            &["#markdown.checkbox"],
        )?;
        session.keys(b"\t")?;
        session.wait_screen(
            &[
                "checked*: false",
                "task.deadline: 2026-12-01",
                "review.deadline: Friday",
                "issue.priority: 3",
                "review.priority:",
            ],
            &[
                "base: #markdown.checkbox",
                "tags: [#urgent",
                "item.2 properties",
            ],
        )?;
        session.keys(b"\t")?;
        session.wait_screen(&["Send the report"], &["review.priority:"])?;
        session.keys(b"p")?;
        session.wait_for("> ▸ base: #markdown.checkbox")?;
        session.wait_screen(
            &[
                "tags: [#urgent, #review]",
                "⚬ issue.priority: 3",
                "⚬ review.priority:",
            ],
            &[],
        )?;
        session.keys(b"jljj")?;
        session.wait_for("> └─▸ #review")?;
        session.keys(b"t")?;
        session.wait_screen(&["#review properties", "final: false"], &[])?;
        session.keys(b"\x1b")?;
        session.wait_screen(&["> └─▸ #review"], &["#review properties"])?;
        session.keys(b"l")?;
        let definition = session.wait_for("    ├─⚬ review.priority:")?;
        assert!(
            definition.lines().any(|line| line
                .split_once("│    ├─⚬ review.priority:")
                .is_some_and(|(_, rest)| rest.trim_start().starts_with('│'))),
            "{definition}"
        );
        session.keys(b"hhh")?;
        session.select_lower_property_row("▸ tags:", "⚬ review.priority:")?;
        Ok(session)
    };
    let mut session = open()?;
    assert_eq!(
        session
            .wait_for("> ⚬ review.priority: 1")?
            .matches("⚬ review.priority: 1")
            .count(),
        1
    );
    session.wait_for("> ⚬ review.priority: 1")?;
    session.keys(b"p")?;
    session.wait_screen(
        &[
            "base: #system.property",
            "description: Priority of the review.",
            "type: Integer",
            "inline: true",
        ],
        &["target-tag:"],
    )?;
    session.keys(b"\x1b")?;
    session.wait_screen(
        &["item.2 properties", "> ⚬ review.priority: 1"],
        &["⁘review.priority properties"],
    )?;
    session.keys(b"e")?;
    session.wait_for("Editing")?;
    session.keys(b"\x1b[F\x7f2\r")?;
    session.wait_until("save the new review priority", |_| {
        fs::read_to_string(&tags).is_ok_and(|text| {
            text.contains("issue.priority: 3") && text.contains("review.priority: 2")
        })
    })?;
    session.keys(b"\x03")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    let mut reopened = open()?;
    reopened.wait_for("> ⚬ review.priority: 2")?;
    reopened.keys(b"p")?;
    reopened.select_lower_property_row("▸ base:", "⚬ inline: true")?;
    reopened.keys(b"e\x1b[A\r")?;
    reopened.wait_until("save review.priority inline setting", |_| {
        fs::read_to_string(root.join(".ardent/config.yaml"))
            .ok()
            .and_then(|text| ardent_core::config::Config::browse_settings(&text).ok())
            .is_some_and(|config| {
                config
                    .tag_definitions
                    .property_definition("review.priority")
                    .is_some_and(|property| !property.inline)
            })
    })?;
    reopened.wait_screen(&["inline: false"], &["Editing", "Saving…"])?;
    reopened.keys(b"q\t")?;
    reopened.wait_screen(
        &["issue.priority: 3", "Send the report"],
        &["review.priority:", "item.2 properties"],
    )?;
    assert!(fs::read_to_string(tags)?.contains("review.priority: 2"));
    reopened.keys(b"qq")?;
    reopened.wait_restored()?;
    assert!(reopened.child.wait()?.success());
    assert_eq!(fs::read_to_string(deadline)?, original_deadline);
    assert_eq!(fs::read_to_string(root.join("notes.md"))?, notes);
    Ok(())
}

#[test]
fn personal_bindings_and_vim_draft_survive_a_trip_to_explorer() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown", "markdown-task"])?;
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nformats: {markdown: {}}\nviews: {markdown-task: {}}\n",
    )?;
    let notes = include_str!("../../../examples/notes.md");
    fs::write(root.join("notes.md"), notes)?;
    let views = root.join(".ardent/views/notes.md");
    fs::create_dir_all(&views)?;
    let stored = views.join("markdown-task.yaml");
    fs::write(
        &stored,
        include_str!("../../../examples/.ardent/views/notes.md/markdown-task.yaml"),
    )?;
    let user = common::temp_dir()?;
    fs::create_dir(user.path().join("ardent"))?;
    fs::write(
        user.path().join("ardent/config.yaml"),
        "schema: 1\nbrowser:\n  property_editor: vim\n  keymap:\n    properties: {next: n}\n    focus: {explorer: Ctrl+Left}\n",
    )?;
    let (master, slave) = pty::open_terminal(30)?;
    let mut command = pty::ardent_command(env!("CARGO_BIN_EXE_ardent"));
    command.env("XDG_CONFIG_HOME", user.path());
    let mut session = Session::open_command(command, root, &slave, master)?;
    session.wait_for("notes.md")?;
    session.open_selected_file()?;
    session.keys(b"\x1b[C\x1b[C\x1b[C\x1b[B\t")?;
    session.wait_screen(&["deadline: 2026-12-01"], &[])?;
    session.keys(b"ne")?;
    session.wait_for("NORMAL")?;
    session.keys(b"cw2032")?;
    session.wait_screen(&["INSERT", "2032-12-01"], &[])?;
    session.keys(b"\x1b[1;5D")?;
    session.wait_focused_pane("Explorer")?;
    session.keys(b"\x0c")?;
    session.wait_focused_pane("Outline")?;
    session.wait_screen(&["INSERT", "2032-12-01"], &[])?;
    session.keys(b"\x1b")?;
    session.wait_for("NORMAL")?;
    session.keys(b"\r")?;
    session.wait_saved_deadline(&stored, "2032-12-01")?;
    session.keys(b"\x03")?;
    assert!(session.child.wait()?.success());
    assert!(fs::read_to_string(stored)?.contains("2032-12-01"));
    assert_eq!(fs::read_to_string(root.join("notes.md"))?, notes);
    Ok(())
}

#[test]
fn edit_a_project_tag_reference_with_the_dropdown() -> io::Result<()> {
    use ardent_core::view::{FieldValue, ViewFile};

    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown"])?;
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  urgent: {color: '#ff0000'}\n  review:\n    color: '#0000ff'\n    properties:\n      route: {type: tag, inline: true, allowed-values: [urgent, markdown.heading]}\n",
    )?;
    let source = include_str!("../../../examples/notes.md");
    fs::write(root.join("notes.md"), source)?;
    let dir = root.join(".ardent/views/notes.md");
    fs::create_dir_all(&dir)?;
    let tags = dir.join("@tags.yaml");
    let mut entry = ViewFile::from_yaml(include_str!(
        "../../../examples/.ardent/views/notes.md/@tags.yaml"
    ))
    .map_err(io::Error::other)?;
    entry.entries[0].fields.shift_remove("issue.priority");
    entry.entries[0].fields.shift_remove("review.priority");
    entry.entries[0]
        .fields
        .insert("review.route".into(), FieldValue::Text("urgent".into()));
    fs::write(&tags, ardent_core::yaml::to_string(&entry)?)?;

    let open = || -> io::Result<Session> {
        let (master, slave) = pty::open_terminal(35)?;
        let mut session = Session::open(root, &slave, master)?;
        session.wait_for("notes.md")?;
        session.open_selected_file()?;
        session.keys(b"\x1b[C\x1b[C\x1b[C\x1b[B")?;
        session.wait_screen(&["item.2 #urgent #review", "Send the report"], &[])?;
        session.keys(b"p")?;
        session.select_lower_property_row("▸ base: #markdown.checkbox", "▸ route:")?;
        Ok(session)
    };
    let mut session = open()?;
    session.keys(b"e")?;
    session.wait_screen(&["Editing", "▸ route: #urgent", "#markdown.heading"], &[])?;
    session.keys(b"\x1b[B")?;
    session.wait_for("▸ route: #markdown.heading")?;
    session.keys(b"\x1b")?;
    session.wait_screen(&["▸ route: urgent"], &["Editing"])?;
    session.keys(b"e\x1b[B\r")?;
    session.wait_screen(&["▸ route: markdown.heading"], &["Editing", "Saving…"])?;
    session.keys(b"qq")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    let saved = ViewFile::from_yaml(&fs::read_to_string(tags)?).map_err(io::Error::other)?;
    assert_eq!(
        saved.entries[0].fields["review.route"],
        FieldValue::Text("markdown.heading".into())
    );
    let mut reopened = open()?;
    reopened.wait_selected_property("▸ route: markdown.heading")?;
    reopened.keys(b"qq")?;
    reopened.wait_restored()?;
    assert!(reopened.child.wait()?.success());
    assert_eq!(fs::read_to_string(root.join("notes.md"))?, source);
    Ok(())
}

#[test]
fn stored_deadline_follows_its_checkbox_across_refresh_and_reopen() -> io::Result<()> {
    const NOTES: &str = include_str!("../../../examples/notes.md");
    const ENTRY: &str = include_str!("../../../examples/.ardent/views/notes.md/markdown-task.yaml");
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown"])?;
    let command = |args: &[&str]| {
        common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .current_dir(root)
            .args(args)
            .output()
    };
    assert!(
        command(&["plugin", "install", "datetime", "--project"])?
            .status
            .success()
    );
    let install = command(&["plugin", "install", "markdown-task", "--project"])?;
    assert!(
        install.status.success(),
        "{}",
        String::from_utf8_lossy(&install.stderr)
    );
    let config = root.join(".ardent/config.yaml");
    let disabled = fs::read_to_string(&config)?;
    let enabled = disabled.replace("views: {}", "views: {markdown-task: {}}");
    fs::write(&config, &enabled)?;
    fs::write(root.join("notes.md"), NOTES)?;
    let entries = root.join(".ardent/views/notes.md");
    fs::create_dir_all(&entries)?;
    let stored = entries.join("markdown-task.yaml");
    fs::write(&stored, ENTRY)?;

    let open = || -> io::Result<Session> {
        let (master, slave) = pty::open_terminal(30)?;
        let mut session = Session::open(root, &slave, master)?;
        session.wait_for("notes.md")?;
        session.open_selected_file()?;
        session.keys(b"\x1b[C\x1b[C\x1b[C\t")?;
        session.wait_screen(&["checked*: false", "Inventory supplies"], &[])?;
        session.keys(b"q\x1b[B\t")?;
        Ok(session)
    };
    let close = |mut session: Session| -> io::Result<()> {
        session.keys(b"qq")?;
        session.wait_restored()?;
        assert!(session.child.wait()?.success());
        Ok(())
    };

    let mut session = open()?;
    let screen = session.wait_for("deadline: 2026-12-01")?;
    assert_eq!(screen.matches("checked*: false").count(), 2);
    assert_eq!(screen.matches("deadline:").count(), 2);
    session.keys(b"q\x1b[B\t")?;
    let screen = session.wait_for("Keep the receipt")?;
    assert_eq!(screen.matches("deadline:").count(), 2);
    let edited = ENTRY.replace("2026-12-01", "2026-12-02");
    fs::write(&stored, &edited)?;
    session.wait_screen(&["deadline: 2026-12-02"], &["deadline: 2026-12-01"])?;
    close(session)?;

    fs::remove_dir_all(root.join(".ardent/cache"))?;
    let mut session = open()?;
    session.wait_for("deadline: 2026-12-02")?;
    close(session)?;
    assert_eq!(fs::read(&stored)?, edited.as_bytes());
    assert_eq!(fs::read(root.join("notes.md"))?, NOTES.as_bytes());

    let invalid = edited.replace("\"2026-12-02\"", "false");
    fs::write(&stored, &invalid)?;
    let sync = command(&["sync"])?;
    assert!(!sync.status.success());
    let diagnostic = String::from_utf8_lossy(&sync.stderr);
    assert!(
        diagnostic.contains("4k2m9qx7tb") && diagnostic.contains("deadline must be text"),
        "{diagnostic}"
    );
    assert_eq!(fs::read(&stored)?, invalid.as_bytes());
    fs::write(&stored, &edited)?;

    fs::write(&config, disabled)?;
    let mut session = open()?;
    session.wait_screen(&["Send the report", "checked*: false"], &["deadline:"])?;
    close(session)?;
    fs::write(&config, enabled)?;
    assert!(
        command(&["plugin", "remove", "markdown-task", "--project"])?
            .status
            .success()
    );
    let mut session = open()?;
    session.wait_screen(&["Send the report", "checked*: false"], &["deadline:"])?;
    close(session)?;
    assert_eq!(fs::read(&stored)?, edited.as_bytes());
    Ok(())
}

#[test]
fn stored_view_queries_other_outlines_and_referring_entries() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown", "markdown-task"])?;
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nformats: {markdown: {}}\nviews: {markdown-task: {}, test-view: {}}\n",
    )?;
    let probe = root.join(".ardent/plugins/test-view");
    fs::create_dir(&probe)?;
    fs::write(
        probe.join("plugin.yaml"),
        "schema: 1\nname: test-view\nversion: 0.1.0\nkind: view\ncomponent: view.wasm\n",
    )?;
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../ardent-format/tests/components/test-view.wasm"),
        probe.join("view.wasm"),
    )?;
    fs::write(root.join("a.md"), "# Selected\n")?;
    fs::write(root.join("b.md"), "# Before\n")?;
    let views = root.join(".ardent/views");
    fs::create_dir_all(views.join("a.md"))?;
    fs::create_dir_all(views.join("b.md"))?;
    fs::write(
        views.join("a.md/test-view.yaml"),
        "schema: 1
entries:
  - id: 4k2m9qx7tb
    created: 2026-11-29T08:00:00Z
    anchor: {path: a.md, fingerprint: '0000000000000000', status: confirmed}
    fields: {file: b.md, target: a.md, expect-label: Before}
",
    )?;
    let referring = views.join("b.md/markdown-task.yaml");
    fs::write(
        &referring,
        "schema: 1
entries:
  - id: m3tz8e5kdp
    created: 2026-11-29T08:00:00Z
    anchor: {path: b.md, fingerprint: '0000000000000000', status: confirmed}
    fields: {deadline: tomorrow, note: 'See @[a.md]'}
    refs:
      - {path: a.md, fingerprint: '0000000000000000', status: confirmed}
",
    )?;
    let sync = || {
        common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .current_dir(root)
            .arg("sync")
            .output()
    };
    let initial = sync()?;
    assert!(
        initial.status.success(),
        "{}",
        String::from_utf8_lossy(&initial.stderr)
    );
    fs::write(root.join("b.md"), "# After\n")?;
    let invalid = sync()?;
    assert!(!invalid.status.success());
    assert!(
        String::from_utf8_lossy(&invalid.stderr).contains("unexpected outline label"),
        "{}",
        String::from_utf8_lossy(&invalid.stderr)
    );
    fs::write(root.join("b.md"), "# Before\n")?;

    let (master, slave) = pty::open_terminal(30)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("b.md")?;
    session.open_selected_file()?;
    session.keys(b"\t")?;
    session.wait_screen(
        &["last-label: Before", "link-summary: deadline: tomorrow"],
        &[],
    )?;
    fs::write(
        &referring,
        fs::read_to_string(&referring)?.replace("tomorrow", "Friday"),
    )?;
    session.wait_screen(&["link-summary: deadline: Friday"], &["deadline: tomorrow"])?;
    session.keys(b"qq")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn compares_inline_properties_from_the_packaged_plugins() -> io::Result<()> {
    let project = common::temp_dir()?;
    let root = project.path();
    common::create_project(root, &["markdown", "rust"])?;
    fs::write(root.join("a.md"), "- [x] Done\n- [ ] Pending\n")?;
    fs::write(root.join("b.rs"), "pub static EAST_FIELD: Gauge = Gauge;\n")?;
    let (master, slave) = pty::open_terminal(28)?;
    let mut session = Session::open(root, &slave, master)?;
    session.wait_for("b.rs")?;
    session.open_selected_file()?;
    session.keys(b"\x1b[C\x1b[C\x1b[C\tq\x1b[B\t")?;
    session.wait_screen(
        &["⚬ checked*: true", "⚬ checked*: false", "- [ ] Pending"],
        &[],
    )?;
    fs::write(root.join("a.md"), "- [ ] Done\n- [ ] Pending\n")?;
    session.wait_screen(&["⚬ checked*: false"], &["⚬ checked*: true"])?;
    session.keys(b"q\x1b[Zj\r\x1b[C\t")?;
    session.wait_screen(
        &[
            "static EAST_FIELD",
            "⚬ visibility: pub",
            "⚬ declared-type*: Gauge",
        ],
        &["⚬ checked"],
    )?;
    session.keys(b"qq")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn highlights_packaged_examples_and_navigates_a_scanner_only_file() -> io::Result<()> {
    use vt100::Color::{Default, Idx};
    let project = common::temp_dir()?;
    let root = project.path();
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let packages = root.join(".ardent/plugins");
    common::create_project(root, &["markdown", "rust"])?;
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nformats: {markdown: {}, rust: {}, probe: {}}\n",
    )?;
    let probe = packages.join("probe");
    fs::create_dir(&probe)?;
    fs::write(
        probe.join("plugin.yaml"),
        "schema: 1\nkind: format\nname: probe\nversion: 0.1.0\ncomponent: format.wasm\nfiles: ['*.probe']\n",
    )?;
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/components/test-scanner.wasm"),
        probe.join("format.wasm"),
    )?;
    fs::copy(examples.join("rust/gauge.rs"), root.join("a.rs"))?;
    fs::copy(examples.join("markdown/shift-log.md"), root.join("b.md"))?;
    fs::write(root.join("c.probe"), "fn plain() {}")?;
    let (master, slave) = pty::open_terminal(32)?;
    pty::resize_to(&slave, 32, 58)?;
    let user = common::temp_dir()?;
    let user_packages = user.path().join("ardent/plugins");
    fs::create_dir_all(&user_packages)?;
    fs::rename(packages.join("rust"), user_packages.join("rust"))?;
    let mut command = pty::ardent_command(env!("CARGO_BIN_EXE_ardent"));
    command.env("XDG_CONFIG_HOME", user.path());
    let mut session = Session::open_command(command, root, &slave, master)?;
    session.wait_for("c.probe")?;
    session.keys(b"\r")?;
    session.wait_source_color("//! Heights", 0, Idx(6))?;
    session.wait_source_color("pub mod gauge", 0, Idx(5))?;
    session.keys(b"\x1b[Zj\r")?;
    session.wait_source_color("# North Pier shift log", 0, Idx(3))?;
    fs::write(root.join("b.md"), "Now `code` here.\n")?;
    session.wait_source_color("Now `code` here.", 4, Idx(2))?;
    session.wait_source_color("Now `code` here.", 0, Default)?;
    session.keys(b"\x1b[Zj\r\x1b[C")?;
    session.wait_source_color("fn plain() {}", 0, Default)?;
    session.wait_until("select the scanner-only child", |screen| {
        screen.contents().lines().any(|line| {
            line.starts_with("│>") && line.trim_end_matches('│').trim_end().ends_with(" text")
        })
    })?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn package_picker_reviews_the_selected_scope_before_writing() -> io::Result<()> {
    let release = release::stage_release()?;
    let project = common::temp_dir()?;
    let home = common::temp_dir()?;
    common::create_project(project.path(), &["rust"])?;
    let project_package = project.path().join(".ardent/plugins/rust");
    let project_files = common::snapshot(&project_package)?;
    let packages = home.path().join("ardent/plugins");
    fs::create_dir_all(&packages)?;
    fs::rename(release.path().join("plugins/rust"), packages.join("rust"))?;

    for confirm in [false, true] {
        let mut command = pty::ardent_command(release.executable());
        command.arg("plugin").env("XDG_CONFIG_HOME", home.path());
        let (master, slave) = pty::open_terminal(24)?;
        let mut session = Session::open_command(command, project.path(), &slave, master)?;
        session.wait_screen(
            &["For my user account", "In this project"],
            &["[ ] markdown"],
        )?;
        session.keys(b"\r")?;
        session.wait_screen(
            &[
                "User plugins",
                "[ ] datetime",
                "[ ] markdown",
                "[ ] markdown-task",
                "[x] rust",
            ],
            &[],
        )?;
        session.keys(b"j jj ")?;
        session.wait_screen(&["[x] markdown", "[ ] rust Remove"], &[])?;
        assert!(packages.join("rust/plugin.yaml").is_file());
        assert!(!packages.join("markdown").exists());
        session.keys(if confirm { b"\r" } else { b"q" })?;
        assert_eq!(session.child.wait()?.success(), confirm);
        assert_eq!(packages.join("rust").exists(), !confirm);
        assert_eq!(packages.join("markdown/plugin.yaml").is_file(), confirm);
        assert_eq!(common::snapshot(&project_package)?, project_files);
    }
    Ok(())
}

#[test]
fn failed_picker_install_preserves_a_third_party_package_marked_for_removal() -> io::Result<()> {
    let release = release::stage_release()?;
    fs::remove_file(release.path().join("plugins/rust/format.wasm"))?;
    let project = common::temp_dir()?;
    let home = common::temp_dir()?;
    let comments = home.path().join("ardent/plugins/comments");
    fs::create_dir_all(&comments)?;
    fs::write(
        comments.join("plugin.yaml"),
        "schema: 1\nkind: view\nname: comments\nversion: '1'\ncomponent: view.wasm\n",
    )?;
    fs::write(comments.join("view.wasm"), b"custom package")?;
    let before = common::snapshot(&comments)?;

    let mut command = pty::ardent_command(release.executable());
    command.arg("plugin").env("XDG_CONFIG_HOME", home.path());
    let (master, slave) = pty::open_terminal(24)?;
    let mut session = Session::open_command(command, project.path(), &slave, master)?;
    session.wait_for("For my user account")?;
    session.keys(b"\r")?;
    session.wait_screen(&["[x] comments", "[ ] markdown-task", "[ ] rust"], &[])?;
    session.keys(b" jjjj ")?;
    session.wait_screen(&["[ ] comments Remove", "[ ] markdown", "[x] rust"], &[])?;
    session.keys(b"\r")?;
    session.wait_for("cannot install rust")?;
    assert!(!session.child.wait()?.success());
    assert_eq!(common::snapshot(&comments)?, before);
    Ok(())
}

#[test]
fn signal_during_second_package_menu_restores_the_terminal() -> io::Result<()> {
    let project = common::temp_dir()?;
    let home = common::temp_dir()?;
    let (master, slave) = pty::open_terminal(24)?;
    use termios::LocalModes;
    let raw_input_flags =
        LocalModes::ICANON | LocalModes::ISIG | LocalModes::ECHO | LocalModes::IEXTEN;
    let original = termios::tcgetattr(&slave)?.local_modes & raw_input_flags;
    let mut command = pty::ardent_command(env!("CARGO_BIN_EXE_ardent"));
    command.arg("plugin").env("XDG_CONFIG_HOME", home.path());
    let mut session = Session::open_command(command, project.path(), &slave, master)?;
    session.wait_for("For my user account")?;
    session.keys(b"\r")?;
    session.wait_for("[ ] rust")?;
    session.signal(Signal::TERM)?;
    assert_eq!(session.child.wait()?.signal(), Some(Signal::TERM.as_raw()));
    assert_eq!(
        termios::tcgetattr(&slave)?.local_modes & raw_input_flags,
        original
    );
    Ok(())
}
