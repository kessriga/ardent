use super::{Session, common, pty, rust_analyzer_available};
use std::fs;
use std::io;

#[test]
fn rust_lsp_renames_the_example_observe_method_and_its_test_callers() -> io::Result<()> {
    if !rust_analyzer_available() {
        return Ok(());
    }

    let gauge = include_str!("../../../../examples/rust/gauge.rs");
    let renamed = gauge.replace("observe(", "observe2(");
    assert_eq!(renamed.matches("observe2(").count(), 4);
    for project_dir in ["examples", "."] {
        let copy = common::temp_dir()?;
        let root = copy.path();
        let package = root.join("examples");
        let project = root.join(project_dir);
        let source = package.join("rust/gauge.rs");
        fs::create_dir_all(package.join("rust"))?;
        fs::write(root.join(".gitignore"), "/target/\n")?;
        fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nresolver = \"3\"\nmembers = [\"examples\"]\n",
        )?;
        fs::write(
            package.join("Cargo.toml"),
            include_str!("../../../../examples/Cargo.toml"),
        )?;
        fs::write(&source, gauge)?;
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
        assert_eq!(fs::read_to_string(&source)?, gauge);
        session.keys(b"y")?;
        session.wait_until("rename both declarations and both observe callers", |_| {
            fs::read_to_string(&source).is_ok_and(|text| text == renamed)
        })?;
        session.wait_for("Plan completed.")?;
        session.keys(b"q")?;
        session.wait_screen(&["fn observe2"], &["Actions:"])?;
        session.keys(b"q")?;
        session.wait_restored()?;
        assert!(session.child.wait()?.success());
    }
    Ok(())
}
