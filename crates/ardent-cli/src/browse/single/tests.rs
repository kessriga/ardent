use super::*;
use std::fs;

fn format_fixture(name: &str) -> io::Result<FormatPlugin> {
    let binary = std::env::current_exe()?;
    // Cargo puts test harnesses in <profile>/deps, beside the CLI tests' isolated home.
    let profile = binary
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| io::Error::other("missing Cargo profile directory"))?;
    let cache = profile.join("ardent-test-home/cache/ardent/compiled/shared");
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    InstalledPackages::for_sync(&repository, None, Some(&cache))
        .and_then(|packages| packages.load_standalone_format(name))
        .map_err(io::Error::other)?
        .ok_or_else(|| io::Error::other(format!("missing {name} format fixture")))
}

fn rust() -> io::Result<FormatPlugin> {
    format_fixture("rust")
}

fn name_edit(document: &Document, name: &str) -> EditTarget {
    document
        .edits
        .values()
        .find(|target| target.row_name == "system.root.name" && target.original == name)
        .expect("format-backed name edit")
        .clone()
}

#[test]
fn validate_and_publish_the_real_file_then_reject_stale_drafts() -> Result<(), SaveError> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("one#file.rs");
    let original = "fn first() {}\nfn second() {}\n";
    fs::write(&path, original)?;
    let (mut session, doc) = Session::start(&path, rust()?)?;
    assert!(doc.tag_entries.is_empty() && doc.tag_choices.is_none());
    for (suffix, action) in [
        ("#fn second", "@set-property system.root.name"),
        ("#fn second/params", ""),
        ("#fn second/body", "@set-property system.node.content"),
    ] {
        let index = doc
            .outline
            .nodes
            .iter()
            .position(|node| node.path.ends_with(suffix))
            .expect("Rust outline node");
        assert_eq!(doc.node_edit_action(index), Some(action), "{suffix}");
    }
    let edit = name_edit(&doc, "second");
    let expected = "fn first() {}\nfn renamed() {}\n";
    let rejected = session
        .save(&edit, "renamed", &|| true, &|candidate| {
            assert_eq!(candidate, expected.as_bytes());
            Err(io::Error::other("invalid for this scope"))
        })
        .expect_err("calling view rejects these bytes");
    assert!(matches!(rejected, SaveError::Rejected(_)));
    assert_eq!(rejected.to_string(), "invalid for this scope");
    assert_eq!(fs::read_to_string(&path)?, original);
    let saved = session
        .save(&edit, "renamed", &|| true, &|_| Ok(()))?
        .expect("new node path");
    assert_eq!(fs::read_to_string(&path)?, expected);
    let refreshed = session.refreshed.take().expect("refreshed source");
    assert_eq!(name_edit(&refreshed, "renamed").node, saved);
    let mut refresh_only = edit.clone();
    refresh_only.node = saved.clone();
    for kind in [
        EditKind::SyncDirectory(ardent_core::layout::PublishedDirectory::capture(
            directory.path(),
        )?),
        EditKind::RefreshSource,
    ] {
        refresh_only.kind = kind;
        let retry = session.save(&refresh_only, "unused", &|| true, &|_| {
            Err(io::Error::other("a refresh must not prepare a write"))
        })?;
        assert_eq!(retry.as_ref(), Some(&saved));
        assert_eq!(fs::read_to_string(&path)?, expected);
    }
    let refreshed_target = name_edit(&refreshed, "first");
    let replace = directory.path().join("replacement.rs");
    fs::write(&replace, expected)?;
    fs::rename(&replace, &path)?;
    assert!(
        session
            .save(&refreshed_target, "wrong", &|| true, &|_| Ok(()))
            .is_err()
    );
    assert_eq!(fs::read_to_string(&path)?, expected);
    let latest = name_edit(&session.reload()?, "first");
    let external = "fn external() {}\n";
    let stale = session.save(&latest, "lost", &|| true, &|_| fs::write(&path, external));
    assert!(stale.is_err());
    assert_eq!(fs::read_to_string(&path)?, external);
    assert!(!directory.path().join(".ardent").exists());
    Ok(())
}

#[test]
fn markdown_list_counts_follow_standalone_file_refresh() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("notes.md");
    let source = "- [x] Done\n- [ ] Next\n";
    fs::write(&path, source)?;
    let (mut session, first) = Session::start(&path, format_fixture("markdown")?)?;
    let list_label = |doc: &Document| {
        assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
        let index = doc
            .outline
            .nodes
            .iter()
            .position(|node| node.type_tag == "markdown.list")
            .expect("Markdown list");
        doc.names[&index].clone()
    };
    assert_eq!(list_label(&first), "list [1/2]");
    fs::write(&path, source.replace("[ ]", "[x]"))?;
    assert_eq!(list_label(&session.reload()?), "list [2/2]");
    Ok(())
}

#[test]
fn standalone_content_edits_preserve_rust_and_yaml_source() -> Result<(), SaveError> {
    let dir = tempfile::tempdir()?;
    for (file, format, source, node, value, expected) in [
        (
            "lib.rs",
            "rust",
            "fn value() -> u8 { 1 }\n",
            "lib.rs#fn value/body",
            "\n    42\n",
            "fn value() -> u8 {\n    42\n}\n",
        ),
        (
            "settings.yaml",
            "yaml",
            "services:\n  - port: '8080' # public\n",
            "settings.yaml#services/item.1/port",
            "9090",
            "services:\n  - port: '9090' # public\n",
        ),
    ] {
        let path = dir.path().join(file);
        fs::write(&path, source)?;
        let (mut session, document) = Session::start(&path, format_fixture(format)?)?;
        let target = document
            .edits
            .values()
            .find(|target| target.node == node && target.row_name == "system.node.content")
            .expect("editable content");
        if format == "yaml" {
            for container in ["settings.yaml#services", "settings.yaml#services/item.1"] {
                let index = document
                    .outline
                    .nodes
                    .iter()
                    .position(|node| node.path == container)
                    .expect("YAML container");
                assert_eq!(document.node_edit_action(index), Some(""));
            }
        }
        assert_eq!(
            session
                .save(target, value, &|| true, &|candidate| {
                    assert_eq!(candidate, expected.as_bytes());
                    Ok(())
                })?
                .as_deref(),
            Some(node)
        );
        assert_eq!(fs::read_to_string(path)?, expected);
        let refreshed = session.refreshed.take().expect("refreshed source");
        assert!(refreshed.edits.values().any(|target| target.node == node
            && target.row_name == "system.node.content"
            && target.original == value));
    }
    assert!(!dir.path().join(".ardent").exists());
    Ok(())
}

#[test]
fn trait_method_inspection_keeps_the_formats_grants_and_argument_constraints() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("api.rs");
    fs::write(&path, "trait Api { fn answer(); }")?;
    let (session, doc) = Session::start(&path, rust()?)?;
    let node = doc
        .outline
        .nodes
        .iter()
        .find(|node| node.label == "fn answer")
        .expect("method");
    let bytes = read_revision(&path, &session.plugin, &doc.action_revision)?;
    let actions = actions::inspect_single(
        session.plugin,
        &session.definitions,
        "api.rs",
        &bytes,
        &node.path,
        &doc.action_revision,
    )?;
    assert!(
        actions
            .set_property
            .iter()
            .any(|offer| offer.declaration == "rust.fn.return-type"
                && offer.node_path == node.path
                && offer.constraint.contains("Rust type"))
    );
    assert!(
        !actions
            .set_property
            .iter()
            .any(|offer| offer.declaration == "rust.vis-item.visibility")
    );
    assert!(actions.create.is_empty() && actions.delete.is_none() && actions.moves.is_empty());
    Ok(())
}

#[test]
fn two_sessions_cannot_both_publish_an_edit_to_the_same_revision() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("concurrent.rs");
    fs::write(&path, "fn original() {}\n")?;
    let plugin = rust()?;
    let (mut first, first_doc) = Session::start(&path, plugin.clone())?;
    let (mut second, second_doc) = Session::start(&path, plugin)?;
    let first_edit = name_edit(&first_doc, "original");
    let second_edit = name_edit(&second_doc, "original");
    let barrier = std::sync::Barrier::new(2);
    let validate = |_: &[u8]| {
        barrier.wait();
        Ok(())
    };
    let outcomes = std::thread::scope(|scope| {
        let a = scope.spawn(|| first.save(&first_edit, "one", &|| true, &validate));
        let b = second.save(&second_edit, "two", &|| true, &validate);
        (a.join().expect("first writer"), b)
    });
    assert_ne!(outcomes.0.is_ok(), outcomes.1.is_ok());
    let written = if outcomes.0.is_ok() { "one" } else { "two" };
    assert_eq!(fs::read_to_string(path)?, format!("fn {written}() {{}}\n"));
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod embedded;

#[test]
fn single_file_checks_plugin_rules_even_without_project_configuration() -> Result<(), SaveError> {
    let directory = tempfile::tempdir()?;
    let package = directory.path().join("plugins/markdown");
    fs::create_dir_all(&package)?;
    let release = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/markdown");
    fs::copy(release.join("format.wasm"), package.join("format.wasm"))?;
    let manifest = fs::read_to_string(release.join("plugin.yaml"))?.replace(
        "  \"heading\":",
        r#"  "heading":
    preconditions:
      set-property:
        - {name: permitted, formula: 'arguments.value != "early"', message: Wait for approval}
    invariants:
      - {name: valid, formula: 'node.name != "invalid"', message: Invalid heading}"#,
    );
    let file = directory.path().join("test.md");
    let original = "# Good\n";
    fs::write(&file, original)?;
    fs::write(
        package.join("plugin.yaml"),
        manifest.replace("arguments.value != \"early\"", "!has(arguments.typo)"),
    )?;
    let invalid = InstalledPackages::for_sync(directory.path(), None, None)
        .and_then(|p| p.load_standalone_format("markdown"))
        .map_err(io::Error::other)?
        .expect("test plugin");
    let error = Session::start(&file, invalid)
        .err()
        .expect("invalid standalone rule");
    assert!(
        error.to_string().contains("unknown argument typo"),
        "{error}"
    );
    fs::write(package.join("plugin.yaml"), manifest)?;
    let format = InstalledPackages::for_sync(directory.path(), None, None)
        .and_then(|p| p.load_standalone_format("markdown"))
        .map_err(io::Error::other)?
        .expect("test plugin");
    let (mut session, doc) = Session::start(&file, format)?;
    let target = name_edit(&doc, "Good");
    let error = session
        .save(&target, "early", &|| true, &|_| Ok(()))
        .expect_err("precondition failed")
        .to_string();
    assert!(error.contains("Wait for approval"), "{error}");
    assert_eq!(fs::read_to_string(&file)?, original);

    session.save(&target, "invalid", &|| true, &|_| Ok(()))?;
    assert_eq!(fs::read_to_string(&file)?, "# invalid\n");
    let invalid = session.reload()?;
    assert!(
        invalid
            .invariant_failures
            .values()
            .any(|msg| msg.contains("Invalid heading"))
    );
    session.save(
        &name_edit(&invalid, "invalid"),
        "Allowed",
        &|| true,
        &|_| Ok(()),
    )?;
    assert!(session.reload()?.invariant_failures.is_empty());
    assert_eq!(fs::read_to_string(file)?, "# Allowed\n");
    Ok(())
}
