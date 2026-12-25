use std::fs;
use std::process::Stdio;

use super::super::{Project, TestResult, common};
use ardent_core::layout;

#[test]
fn competing_creates_preserve_both_inserts_in_source_and_structure() -> TestResult {
    let project = Project::new()?;
    let file = "src/shared.rs";
    let parent = "src/shared.rs#impl Shared";
    project.write(file, "impl Shared {}\n")?;
    project.sync()?.assert_success();

    let lock = layout::open_lock(&project.path(".ardent").join(layout::LOCK_FILE))?;
    lock.lock()?;
    let spawn = |name| {
        common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .args([
                "action",
                "run",
                parent,
                "create-node",
                "rust.fn",
                "--name",
                name,
            ])
            .current_dir(project.root())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
    };
    let first = spawn("first")?;
    let second = spawn("second")?;
    drop(lock);

    for process in [first, second] {
        let output = process.wait_with_output()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let bytes = fs::read_to_string(project.path(file))?;
    let structure = ardent_core::structure::Structure::from_yaml(&project.structure(file)?)?;
    for name in ["first", "second"] {
        assert_eq!(bytes.matches(&format!("fn {name}() {{}}")).count(), 1);
        assert!(
            structure.outline.nodes.iter().any(
                |node| node.path == format!("{parent}/fn {name}") && node.type_tag == "rust.fn"
            )
        );
    }
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn create_preserves_binary_and_empty_source_extended_attributes() -> TestResult {
    use rustix::fs::{self as posix, XattrFlags};
    let project = Project::new()?;
    let file = "src/metadata.rs";
    project.write(file, "impl Engine {}\n")?;
    let path = project.path(file);
    let attrs: [(&str, &[u8]); 2] = [
        ("user.ardent-label", b"user\x00metadata\xff"),
        ("user.ardent-empty", b""),
    ];
    for (name, value) in attrs {
        posix::setxattr(&path, name, value, XattrFlags::empty())?;
    }
    #[cfg(target_os = "macos")]
    let created = path.metadata()?.created()?;

    let result = common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
        .args([
            "action",
            "run",
            "src/metadata.rs#impl Engine",
            "create-node",
            "rust.fn",
            "--name",
            "start",
        ])
        .current_dir(project.root())
        .output()?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    for (name, expected) in attrs {
        let mut value = [0; 32];
        let len = posix::getxattr(&path, name, value.as_mut_slice())?;
        assert_eq!(&value[..len], expected);
    }
    #[cfg(target_os = "macos")]
    assert_eq!(path.metadata()?.created()?, created);
    Ok(())
}

#[cfg(windows)]
#[test]
fn create_preserves_windows_named_stream_and_creation_time() -> TestResult {
    let project = Project::new()?;
    let file = "src/metadata.rs";
    project.write(file, "impl Engine {}\n")?;
    let path = project.path(file);
    let stream = path.with_file_name("metadata.rs:ardent-label");
    fs::write(&stream, b"private\x00metadata")?;
    let created = path.metadata()?.created()?;

    let result = common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
        .args([
            "action",
            "run",
            "src/metadata.rs#impl Engine",
            "create-node",
            "rust.fn",
            "--name",
            "start",
        ])
        .current_dir(project.root())
        .output()?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(fs::read(&stream)?, b"private\x00metadata");
    assert_eq!(path.metadata()?.created()?, created);
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
fn create_obeys_a_write_acl_when_unix_write_bits_are_clear() -> TestResult {
    use exacl::{AclEntry, Perm};
    use std::os::unix::fs::PermissionsExt;

    let project = Project::new()?;
    let file = "src/access.rs";
    let original = "impl Engine {}\n";
    project.write(file, original)?;
    let path = project.path(file);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444))?;
    exacl::setfacl(&[&path], &[], None)?;
    let create = || {
        common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .args([
                "action",
                "run",
                "src/access.rs#impl Engine",
                "create-node",
                "rust.fn",
                "--name",
                "start",
            ])
            .current_dir(project.root())
            .output()
    };
    assert!(!create()?.status.success());
    assert_eq!(fs::read_to_string(&path)?, original);

    let grant = [AclEntry::allow_group("everyone", Perm::WRITE, None)];
    exacl::setfacl(&[&path], &grant, None)?;
    let result = create()?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(fs::read_to_string(&path)?.contains("fn start() {}"));
    assert_eq!(path.metadata()?.permissions().mode() & 0o777, 0o444);
    assert_eq!(exacl::getfacl(&path, None)?, grant);
    Ok(())
}

#[test]
fn inserting_before_an_annotated_node_preserves_the_anchor_and_reference() -> TestResult {
    for (file, source, parent, kind, segment) in [
        (
            "a.rs",
            "/// Old\nfn f() {}\n",
            "a.rs#fn f",
            "rust.doc-comment",
            "a.rs#fn f/doc-comment",
        ),
        ("a.md", "```\nOld\n", "a.md", "markdown.code", "a.md#code"),
    ] {
        let project = Project::new()?;
        project.write(file, source)?;
        let view = format!(".ardent/views/{file}/comments.yaml");
        project.write(&view, &format!(
            "schema: 1\nentries:\n  - anchor: {{path: '{segment}.1', fingerprint: '0000000000000000', status: confirmed}}\n    fields: {{text: 'about Old @[{segment}.1]'}}\n"
        ))?;
        project.sync()?.assert_success();
        let read = || fs::read_to_string(project.path(&view));
        let before = ardent_core::view::ViewFile::from_yaml(&read()?)?;
        let output = common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .args([
                "action",
                "run",
                parent,
                "create-node",
                kind,
                if kind == "markdown.code" {
                    "--code"
                } else {
                    "--content"
                },
                "New",
            ])
            .current_dir(project.root())
            .output()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        for _ in 0..2 {
            let text = read()?;
            let after = ardent_core::view::ViewFile::from_yaml(&text)?;
            let entry = &after.entries[0];
            assert_eq!(entry.anchor.link.path, format!("{segment}.2"));
            assert_eq!(
                entry.anchor.link.fingerprint,
                before.entries[0].anchor.link.fingerprint
            );
            assert_eq!(entry.refs[0].path, entry.anchor.link.path);
            assert!(text.contains(&format!("@[{segment}.2]")));
            project.sync()?.assert_success();
        }
    }
    Ok(())
}
