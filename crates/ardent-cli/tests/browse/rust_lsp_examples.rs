use super::{Session, common, pty, rust_analyzer_available};
use std::fs;
use std::io;

#[test]
fn rust_lsp_renames_the_example_observe_method_across_modules_and_files() -> io::Result<()> {
    if !rust_analyzer_available() {
        return Ok(());
    }

    let sources = [
        (
            "gauge.rs",
            include_str!("../../../../examples/rust/gauge.rs"),
            4,
        ),
        (
            "station_report.rs",
            include_str!("../../../../examples/rust/station_report.rs"),
            1,
        ),
        (
            "tide_alert.rs",
            include_str!("../../../../examples/rust/tide_alert.rs"),
            1,
        ),
    ];
    for project_dir in ["examples", "."] {
        let copy = common::temp_dir()?;
        let root = copy.path();
        let package = root.join("examples");
        let project = root.join(project_dir);
        let rust = package.join("rust");
        fs::create_dir_all(&rust)?;
        fs::write(root.join(".gitignore"), "/target/\n")?;
        fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nresolver = \"3\"\nmembers = [\"examples\"]\n",
        )?;
        fs::write(
            package.join("Cargo.toml"),
            include_str!("../../../../examples/Cargo.toml"),
        )?;
        for (file, source, occurrences) in sources {
            assert_eq!(source.matches("observe(").count(), occurrences, "{file}");
            fs::write(rust.join(file), source)?;
        }
        fs::write(
            package.join("rust/shift_log.rs"),
            include_str!("../../../../examples/rust/shift_log.rs"),
        )?;
        common::create_project(&project, &["rust"])?;

        let (master, slave) = pty::open_terminal(60)?;
        pty::resize_to(&slave, 60, 140)?;
        let mut session = Session::open(&project, &slave, master)?;
        session.wait_focused_pane("Explorer")?;
        if project_dir == "." {
            session.wait_for("▸ examples/")?;
            session.keys(b"lj")?;
        }
        session.wait_for("▸ rust/")?;
        session.keys(b"lj")?;
        session.wait_for("gauge.rs")?;
        session.open_selected_file()?;
        session.keys(b"jjl")?;
        session.wait_for("impl Observe for Gauge")?;
        session.keys(b"jjjjjl")?;
        session.wait_for("fn observe")?;
        session.keys(b"jjjr")?;
        session.wait_for("new-name:")?;
        session.keys(b"observe2\r")?;
        session.wait_for("Apply reviewed edit?")?;
        session.keys(b"l")?;
        let prefix = if project_dir == "." {
            "examples/rust"
        } else {
            "rust"
        };
        for (file, original, _) in sources {
            session.wait_screen(
                &[&format!("▸ file: {prefix}/{file}")],
                &["▾ target:", "▸ target:"],
            )?;
            assert_eq!(fs::read_to_string(rust.join(file))?, original);
        }
        session.keys(b"y")?;
        session.wait_for("Plan completed.")?;
        for (file, original, _) in sources {
            assert_eq!(
                fs::read_to_string(rust.join(file))?,
                original.replace("observe(", "observe2("),
                "{file}"
            );
        }
        session.keys(b"q")?;
        session.wait_screen(&["fn observe2"], &["Actions:"])?;
        session.keys(b"q")?;
        session.wait_restored()?;
        assert!(session.child.wait()?.success());
    }
    Ok(())
}
