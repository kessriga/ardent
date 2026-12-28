use super::super::{Project, Run, TestResult, common};
use ardent_core::view::{FieldValue, Status, ViewFile};
use ardent_core::yaml;
use std::{fs, io};

fn assert_result(project: &Project, stdout: Vec<u8>, target: &str) -> TestResult {
    let offered = common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
        .current_dir(project.root())
        .args(["action", "list", "--with-revision", target])
        .output()?;
    assert!(
        offered.status.success(),
        "{}",
        String::from_utf8_lossy(&offered.stderr)
    );
    let output = String::from_utf8(offered.stdout)?;
    let revision = output.lines().next().ok_or("missing action revision")?;
    assert!(revision.starts_with("revision "));
    assert_eq!(
        String::from_utf8(stdout)?.lines().collect::<Vec<_>>(),
        [target, revision]
    );
    Ok(())
}

fn install_test_view(project: &Project) -> TestResult {
    project.write(
        ".ardent/config.yaml",
        "schema: 1\nformats: {markdown: {}}\nviews: {test-view: {}}\n",
    )?;
    project.write(
        ".ardent/plugins/test-view/plugin.yaml",
        "schema: 1\nname: test-view\nversion: 0.1.0\nkind: view\ncomponent: view.wasm\n",
    )?;
    fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../ardent-format/tests/components/test-view.wasm"),
        project.path(".ardent/plugins/test-view/view.wasm"),
    )?;
    Ok(())
}

fn heading_action(project: &Project, args: &[&str]) -> io::Result<Run> {
    common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
        .current_dir(project.root())
        .arg("action")
        .args(args)
        .args(["notes.md#Plan", "set-property", "name", "Design"])
        .output()
        .map(Run)
}

fn heading_review(project: &Project) -> io::Result<serde_json::Value> {
    let preview = heading_action(project, &["preview"])?;
    Ok(serde_json::from_str(&preview.assert_success().stdout())?)
}

fn publish_heading(project: &Project, review: &serde_json::Value) -> TestResult {
    let digest = review["digest"].as_str().ok_or("missing approval")?;
    heading_action(project, &["run", "--digest", digest])?.assert_success();
    Ok(())
}

fn view(file: &str) -> String {
    format!(".ardent/views/{file}.md/test-view.yaml")
}

fn write_view(project: &Project, file: &str, anchor: &str, fields: &str) -> io::Result<()> {
    project.write(&view(file), &format!("schema: 1\nentries:\n- anchor: {{path: '{anchor}', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{{fields}}}\n"))
}

fn assert_stale_heading(project: &Project, review: &serde_json::Value) -> TestResult {
    let digest = review["digest"].as_str().ok_or("missing approval")?;
    let result = heading_action(project, &["run", "--digest", digest])?;
    assert_ne!(result.code(), Some(0));
    assert!(
        result.stderr().contains("Preview the action again"),
        "{}",
        result.stderr()
    );
    assert_eq!(fs::read_to_string(project.path("notes.md"))?, "# Plan\n");
    Ok(())
}

#[test]
fn restored_confirmed_reference_becomes_live_without_a_view_write() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "# Design\n")?;
    project.write("other.md", "# Index\n")?;
    write_view(
        &project,
        "other",
        "other.md#Index",
        "note: 'See @[notes.md#Design]'",
    )?;
    project.sync()?.assert_success();
    let path = project.path(&view("other"));
    let saved = fs::read(&path)?;
    fs::remove_file(&path)?;
    project.write("notes.md", "# Plan\n")?;
    project.sync()?.assert_success();
    let review = heading_review(&project)?;
    fs::write(&path, &saved)?;
    assert_stale_heading(&project, &review)?;
    let actual = heading_review(&project)?;
    assert!(
        actual["notes"].to_string().contains("other.md#Index"),
        "{actual}"
    );
    publish_heading(&project, &actual)?;
    assert_eq!(fs::read(path)?, saved);
    Ok(())
}

#[test]
fn a_removed_destination_marker_cannot_publish_a_backlink() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "# Design\n")?;
    project.write("other.md", "# Index\n")?;
    write_view(
        &project,
        "other",
        "other.md#Index",
        "note: 'See @[notes.md#Design]'",
    )?;
    project.sync()?.assert_success();
    let path = project.path(&view("other"));
    let stale = fs::read_to_string(&path)?.replace("See @[notes.md#Design]", "No links");
    fs::write(&path, &stale)?;
    project.write("notes.md", "# Plan\n")?;
    project.sync()?.assert_success();
    let review = heading_review(&project)?;
    fs::write(&path, stale)?;
    assert_stale_heading(&project, &review)?;
    let review = heading_review(&project)?;
    assert!(review["notes"].to_string().contains("other.md#Index"));
    publish_heading(&project, &review)?;
    let saved = fs::read_to_string(&path)?;
    assert!(saved.contains("No links") && !saved.contains("refs:"));
    let backlinks = project.path(".ardent/cache/backlinks.yaml");
    assert!(!fs::read_to_string(&backlinks)?.contains("notes.md#Design"));
    fs::remove_dir_all(project.path(".ardent/cache"))?;
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(path)?, saved);
    assert!(!fs::read_to_string(backlinks)?.contains("notes.md#Design"));
    Ok(())
}

#[test]
fn approval_covers_generated_metadata_and_final_entry_order() -> TestResult {
    for existing_id in ["", "id: 4k2m9qx7tb\n  "] {
        let project = Project::new()?;
        install_test_view(&project)?;
        project.write("notes.md", "# Plan\n")?;
        project.write("a.md", "# A\n# Spare\n")?;
        project.write("b.md", "# B\n")?;
        project.sync()?.assert_success();
        let original = format!(
            "schema: 1
entries:
- id: zzzzzzzzzz
  created: 2026-11-29T08:00:00Z
  anchor: {{path: 'a.md#A', fingerprint: '0000000000000000', status: confirmed}}
  fields: {{link: '@[notes.md#Plan]'}}
- {existing_id}anchor: {{path: 'a.md#Spare', fingerprint: '0000000000000000', status: confirmed}}
  fields: {{file: b.md, expect-label: B}}
"
        );
        project.write(&view("a"), &original)?;
        let review = heading_review(&project)?;
        project.write("b.md", "# Replacement\n")?;
        assert_stale_heading(&project, &review)?;
        let path = project.path(&view("a"));
        assert_eq!(fs::read_to_string(&path)?, original);
        project.write("b.md", "# B\n")?;
        publish_heading(&project, &review)?;
        let saved = ViewFile::from_yaml(&fs::read_to_string(path)?)?;
        assert!(
            saved
                .entries
                .iter()
                .all(|entry| entry.id.is_some() && entry.created.is_some())
        );
        assert_eq!(
            saved.entries[0].anchor.link.path == "a.md#Spare",
            existing_id.is_empty()
        );
    }
    Ok(())
}

#[test]
fn an_unchanged_neighbor_does_not_trigger_a_foreign_id_repair() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "# Plan\n")?;
    project.write("a.md", "# A\n# Spare\n")?;
    project.write("b.md", "# B\n")?;
    project.sync()?.assert_success();
    project.write(
        &view("a"),
        "schema: 1
entries:
- id: 2k2m9qx7tb
  anchor: {path: 'a.md#A', fingerprint: '0000000000000000', status: confirmed}
  fields: {link: '@[notes.md#Plan]'}
- id: 4k2m9qx7tb
  anchor: {path: 'a.md#Spare', fingerprint: '0000000000000000', status: confirmed}
  fields: {text: Spare}
",
    )?;
    let review = heading_review(&project)?;
    let foreign = "schema: 1
entries:
- id: 4k2m9qx7tb
  anchor: {path: 'b.md#B', fingerprint: '0000000000000000', status: confirmed}
  fields: {text: Other}
";
    project.write(&view("b"), foreign)?;
    assert_eq!(heading_review(&project)?, review);
    publish_heading(&project, &review)?;
    let path = project.path(&view("b"));
    assert_eq!(fs::read_to_string(&path)?, foreign);
    project.sync()?.assert_success();
    assert!(!fs::read_to_string(path)?.contains("4k2m9qx7tb"));
    Ok(())
}

#[test]
fn duplicate_backlink_ids_settle_before_the_rename_is_approved() -> TestResult {
    for (approved, cached) in [
        (false, Some(Status::Confirmed)),
        (true, Some(Status::Orphan)),
        (true, None),
    ] {
        let project = Project::new()?;
        install_test_view(&project)?;
        project.write("notes.md", "# Plan\n")?;
        project.write("a.md", "# A\n# Spare\n# Secondary\n")?;
        project.write(
            &view("a"),
            "schema: 1
entries:
- id: 2k2m9qx7tb
  anchor: {path: 'a.md#A', fingerprint: '0000000000000000', status: confirmed}
  fields: {link: '@[notes.md#Plan]', target: 'README.md#Readme'}
- id: zzzzzzzzzz
  anchor: {path: 'a.md#Spare', fingerprint: '0000000000000000', status: confirmed}
  fields: {text: First, link: '@[README.md#Readme]'}
- id: yyyyyyyyyy
  anchor: {path: 'a.md#Secondary', fingerprint: '0000000000000000', status: confirmed}
  fields: {text: Second, link: '@[README.md#Readme]'}
",
        )?;
        project.sync()?.assert_success();
        let path = project.path(&view("a"));
        let original = fs::read_to_string(&path)?;
        assert!(original.contains("link-summary: First"));
        let mut stored = ViewFile::from_yaml(&original)?;
        stored.entries[2].id = stored.entries[1].id.clone();
        if let Some(status) = cached {
            stored.entries[2].refs[0].status = status;
        } else {
            // The first lookup returns no backlinks at all.
            stored.entries[1].refs.clear();
            stored.entries[2].refs.clear();
        }
        let input = yaml::to_string(&stored)?;
        fs::write(&path, &input)?;
        let review = heading_review(&project)?;
        let notes = review["notes"]
            .as_array()
            .ok_or("missing notes")?
            .iter()
            .filter_map(serde_json::Value::as_str)
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(fs::read_to_string(&path)?, input);
        assert!(
            notes.contains("link-summary = \"Second\"")
                && notes.contains("entry 2 (a.md#Spare)")
                && notes.contains("entry 3 (a.md#Secondary)"),
            "{notes}"
        );
        if approved {
            publish_heading(&project, &review)?;
        } else {
            heading_action(&project, &["run"])?.assert_success();
        }
        let saved = fs::read_to_string(&path)?;
        assert_eq!(saved.matches("id: zzzzzzzzzz").count(), 1);
        assert!(saved.contains("link-summary: Second"), "{saved}");
        fs::remove_dir_all(project.path(".ardent/cache"))?;
        project.sync()?.assert_success();
        assert_eq!(fs::read_to_string(&path)?, saved);
    }
    Ok(())
}

#[test]
fn review_follows_backlinks_to_their_final_file_and_position() -> TestResult {
    for misplaced in [false, true] {
        let project = Project::new()?;
        install_test_view(&project)?;
        project.write("notes.md", "# Plan\n")?;
        project.write("a.md", "# A\n")?;
        project.write("b.md", "# First\n# Second\n")?;
        write_view(
            &project,
            "a",
            "a.md#A",
            "link: '@[notes.md#Plan]', target: 'README.md#Readme'",
        )?;
        project.write(
            &view("b"),
            "schema: 1
entries:
- id: zzzzzzzzzz
  anchor: {path: 'b.md#First', fingerprint: '0000000000000000', status: confirmed}
  fields: {text: First, link: '@[README.md#Readme]'}
- id: yyyyyyyyyy
  anchor: {path: 'b.md#Second', fingerprint: '0000000000000000', status: confirmed}
  fields: {text: Second, link: '@[README.md#Readme]'}
",
        )?;
        project.sync()?.assert_success();
        let observer = project.path(&view("a"));
        let providers = project.path(&view("b"));
        let mut a = ViewFile::from_yaml(&fs::read_to_string(&observer)?)?;
        let mut b = ViewFile::from_yaml(&fs::read_to_string(&providers)?)?;
        if misplaced {
            let mut second = b.entries.remove(1);
            second.id = b.entries[0].id.clone();
            a.entries.push(second);
            fs::write(&observer, yaml::to_string(&a)?)?;
        } else {
            b.entries[1].id = None;
            b.entries[1].created = None;
        }
        let before = yaml::to_string(&b)?;
        fs::write(&providers, &before)?;
        let review = heading_review(&project)?;
        let notes = review["notes"].to_string();
        assert_eq!(fs::read_to_string(&providers)?, before);
        assert!(
            notes.contains("views/b.md/test-view.yaml") && notes.contains("b.md#Second"),
            "{notes}"
        );
        if misplaced {
            assert!(
                notes.contains("move to views/b.md/test-view.yaml"),
                "{notes}"
            );
        } else {
            for detail in [
                "add creation time",
                "b.md#First",
                "move to position 1",
                "move to position 2",
            ] {
                assert!(notes.contains(detail), "{notes}");
            }
        }
        publish_heading(&project, &review)?;
        let saved = fs::read_to_string(&observer)?;
        let stored = fs::read_to_string(&providers)?;
        let expected = if misplaced { "First" } else { "Second" };
        assert!(
            saved.contains(&format!("link-summary: {expected}")),
            "{saved}"
        );
        assert_eq!(ViewFile::from_yaml(&saved)?.entries.len(), 1);
        let entries = ViewFile::from_yaml(&stored)?.entries;
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].anchor.link.path, format!("b.md#{expected}"));
        let assigned = entries[0].id.as_deref().ok_or("missing ID")?;
        assert!(notes.contains(&format!("assign ID {assigned}")), "{notes}");
        assert!(entries[0].created.is_some());
        fs::remove_dir_all(project.path(".ardent/cache"))?;
        project.sync()?.assert_success();
        assert_eq!(fs::read_to_string(&observer)?, saved);
        assert_eq!(fs::read_to_string(&providers)?, stored);
    }
    Ok(())
}

#[test]
fn approval_binds_every_preserved_owner_of_an_affected_id() -> TestResult {
    let project = Project::new()?;
    install_test_view(&project)?;
    project.write("notes.md", "# Plan\n")?;
    project.write("a.md", "# A\n")?;
    project.write("b.md", "# B\n")?;
    project.sync()?.assert_success();
    let entry = |anchor: &str, fields: &str| {
        format!(
            "schema: 1
entries:
- id: 5k2m9qx7tb
  anchor: {{path: '{anchor}', fingerprint: '0000000000000000', status: confirmed}}
  fields: {{{fields}}}
"
        )
    };
    let active = entry("notes.md#Plan", "text: Active");
    let a = entry("a.md#A", "file: a.md, expect-label: Wrong");
    let b = entry("b.md#B", "file: b.md, expect-label: Wrong");
    project.write(&view("notes"), &active)?;
    project.write(&view("b"), &b)?;
    let single = heading_review(&project)?;
    project.write(&view("a"), &a)?;
    assert_stale_heading(&project, &single)?;
    assert_eq!(fs::read_to_string(project.path(&view("notes")))?, active);
    let both = heading_review(&project)?;
    let notes = both["notes"].to_string();
    for detail in ["cannot be repaired", "entry 1 (a.md#A)", "entry 1 (b.md#B)"] {
        assert!(notes.contains(detail), "{notes}");
    }
    project.write(&view("a"), &a.replace("a.md#A", "a.md#Other"))?;
    assert_stale_heading(&project, &both)?;
    project.write(&view("a"), &a)?;
    publish_heading(&project, &both)?;
    assert_eq!(fs::read_to_string(project.path(&view("a")))?, a);
    assert_eq!(fs::read_to_string(project.path(&view("b")))?, b);
    assert!(!fs::read_to_string(project.path(&view("notes")))?.contains("5k2m9qx7tb"));
    let error = project.sync()?.stderr();
    assert!(
        error.contains("cannot be repaired")
            && error.contains("a.md#A")
            && error.contains("b.md#B"),
        "{error}"
    );
    Ok(())
}

#[test]
fn approval_tracks_the_entry_that_keeps_a_duplicate_id() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "# Plan\n")?;
    project.write("a.md", "# A\n# Another\n")?;
    project.sync()?.assert_success();
    let entry = |id: &str, owner: &str| {
        format!(
            "- id: {id}
  anchor: {{path: '{owner}', fingerprint: '0000000000000000', status: confirmed}}
  fields: {{text: Note}}
"
        )
    };
    let header = "schema: 1\nentries:\n";
    project.write(
        &view("notes"),
        &format!("{header}{}", entry("5k2m9qx7tb", "notes.md#Plan")),
    )?;
    let first = entry("5k2m9qx7tb", "a.md#A");
    let second = entry("4k2m9qx7tb", "a.md#Another");
    let original = format!("{header}{first}{second}");
    project.write(&view("a"), &original)?;
    let review = heading_review(&project)?;
    for change in [
        format!("{header}{second}{first}"),
        format!("{header}{}{second}", entry("5k2m9qx7tb", "a.md#Another")),
        format!(
            "{header}{}{}",
            entry("4k2m9qx7tb", "a.md#A"),
            entry("5k2m9qx7tb", "a.md#Another")
        ),
    ] {
        project.write(&view("a"), &change)?;
        assert_stale_heading(&project, &review)?;
        assert_eq!(fs::read_to_string(project.path(&view("a")))?, change);
    }
    let unrelated = format!("{header}{first}{}", second.replace("Note", "Later"));
    project.write(&view("a"), &unrelated)?;
    publish_heading(&project, &review)?;
    assert_eq!(fs::read_to_string(project.path(&view("a")))?, unrelated);
    Ok(())
}

#[test]
fn heading_reconciliation_uses_the_final_backlink_order() -> TestResult {
    for approved in [false, true] {
        let project = Project::new()?;
        install_test_view(&project)?;
        project.write("notes.md", "# Plan\n")?;
        project.write("b.md", "# B\n")?;
        project.write("y.md", "# Y\n")?;
        project.write("z.md", "# Z\n")?;
        for (file, anchor, fields) in [
            (
                "a",
                "notes.md#Design",
                "text: First, link: '@[README.md#Readme]'",
            ),
            ("b", "b.md#B", "text: Second, link: '@[README.md#Readme]'"),
            ("y", "y.md#Y", "target: 'README.md#Readme'"),
            (
                "z",
                "z.md#Z",
                "target: 'README.md#Readme', link: '@[notes.md#Plan]'",
            ),
        ] {
            write_view(&project, file, anchor, fields)?;
        }
        project.sync()?.assert_success();
        let unrelated = "schema: 1\nentries:\n- anchor: {path: 'docs/spec.md', fingerprint: '0000000000000000', status: confirmed}\n  fields: {file: b.md}\n";
        project.write(&view("docs/spec"), unrelated)?;
        let observer = project.path(&view("z"));
        let indirect = project.path(&view("y"));
        assert!(fs::read_to_string(&indirect)?.contains("link-summary: First"));
        let before = fs::read_to_string(&observer)?;
        assert!(before.contains("link-summary: First"), "{before}");
        if approved {
            let review = heading_review(&project)?;
            let notes = review["notes"].as_array().ok_or("missing notes")?;
            for owner in ["y.md#Y", "z.md#Z"] {
                assert!(
                    notes.iter().any(|note| note
                        .as_str()
                        .is_some_and(|text| text.contains(owner) && text.contains("Second"))),
                    "{review}"
                );
            }
            assert_eq!(fs::read_to_string(&observer)?, before);
            assert!(project.path(&view("a")).exists());
            publish_heading(&project, &review)?;
        } else {
            heading_action(&project, &["run"])?.assert_success();
        }
        assert!(!project.path(&view("a")).exists());
        let published = fs::read_to_string(&observer)?;
        assert!(
            published.contains("link-summary: Second") && published.contains("@[notes.md#Design]"),
            "{published}"
        );
        assert_eq!(
            fs::read_to_string(project.path(&view("docs/spec")))?,
            unrelated
        );
        let updated = fs::read_to_string(&indirect)?;
        assert!(updated.contains("link-summary: Second"), "{updated}");
        let moved = fs::read(project.path(&view("notes")))?;
        fs::remove_dir_all(project.path(".ardent/cache"))?;
        project.sync()?.assert_success();
        assert_eq!(fs::read_to_string(&observer)?, published);
        assert_eq!(fs::read_to_string(&indirect)?, updated);
        assert_eq!(fs::read(project.path(&view("notes")))?, moved);
    }
    Ok(())
}

#[test]
fn heading_reconciliation_follows_external_changes_before_selecting_backlinks() -> TestResult {
    #[derive(Clone, Copy)]
    enum Change {
        MovedAnchor,
        RenamedTarget,
        DerivedLink,
    }

    for change in [
        Change::MovedAnchor,
        Change::RenamedTarget,
        Change::DerivedLink,
    ] {
        for approved in [false, true] {
            let project = Project::new()?;
            install_test_view(&project)?;
            project.write("notes.md", "# Plan\n")?;
            project.write("a.md", "# A\n")?;
            project.write(
                "b.md",
                "# Spare\n\nunique spare body\n# Secondary\n\nunique secondary\n",
            )?;
            project.write("z.md", "# Z\n")?;
            project.write("unrelated.md", "# Unrelated\n")?;
            let index = "# Index\n\nunique index body\n";
            let initial = match change {
                Change::RenamedTarget => "# Old\n\nunique index body\n",
                _ => index,
            };
            project.write("other.md", initial)?;
            write_view(
                &project,
                "a",
                "a.md#A",
                "link: '@[notes.md#Plan]', target: 'other.md#Index'",
            )?;
            let first = match change {
                Change::MovedAnchor => "link: '@[other.md#Index]'",
                Change::RenamedTarget => "link: '@[other.md#Old]'",
                Change::DerivedLink => "file: z.md",
            };
            project.write(
                &view("b"),
                &format!(
                    "schema: 1
entries:
- id: zzzzzzzzzz
  anchor: {{path: 'b.md#Spare', fingerprint: '0000000000000000', status: confirmed}}
  fields: {{text: First, {first}}}
- id: yyyyyyyyyy
  anchor: {{path: 'b.md#Secondary', fingerprint: '0000000000000000', status: confirmed}}
  fields: {{text: Second, link: '@[other.md#Index]'}}
"
                ),
            )?;
            project.sync()?.assert_success();
            write_view(
                &project,
                "unrelated",
                "unrelated.md#Unrelated",
                "file: b.md",
            )?;
            let unrelated = project.path(&view("unrelated"));
            let untouched = fs::read(&unrelated)?;
            let previous = heading_review(&project)?;
            let expected = match change {
                Change::MovedAnchor => {
                    project.write("b.md", "# Secondary\n\nunique secondary\n")?;
                    project.write("z.md", "# Spare\n\nunique spare body\n")?;
                    "Second"
                }
                Change::RenamedTarget => {
                    project.write("other.md", index)?;
                    "First"
                }
                Change::DerivedLink => {
                    project.write("z.md", "# @[other.md#Index]\n")?;
                    "First"
                }
            };
            let observer = project.path(&view("a"));
            let providers = project.path(&view("b"));
            let destination = project.path(&view("z"));
            let before = fs::read(&providers)?;
            let review = heading_review(&project)?;
            assert_ne!(previous["digest"], review["digest"]);
            let notes = review["notes"].as_array().ok_or("missing notes")?;
            if matches!(change, Change::MovedAnchor) {
                assert!(
                    notes
                        .iter()
                        .any(|note| note.as_str().is_some_and(
                            |text| text.contains("b.md#Spare") && text.contains("z.md#Spare")
                        )),
                    "{review}"
                );
            }
            let detail = format!("link-summary = \"{expected}\"");
            assert!(
                notes
                    .iter()
                    .any(|note| note.as_str().is_some_and(|text| text.contains(&detail))),
                "{review}"
            );
            assert!(
                !review["notes"].to_string().contains("unrelated"),
                "{review}"
            );
            if approved {
                assert_stale_heading(&project, &previous)?;
                assert_eq!(fs::read(&providers)?, before);
                assert!(!destination.exists());
                publish_heading(&project, &review)?;
            } else {
                heading_action(&project, &["run"])?.assert_success();
            }
            assert_eq!(fs::read(&unrelated)?, untouched);
            let saved = fs::read_to_string(&observer)?;
            assert!(
                saved.contains(&format!("link-summary: {expected}")),
                "{saved}"
            );
            let published = fs::read_to_string(&providers)?;
            let moved = match change {
                Change::MovedAnchor => {
                    let entry = fs::read_to_string(&destination)?;
                    assert!(entry.contains("z.md#Spare") && !published.contains("text: First"));
                    Some(entry)
                }
                _ => {
                    assert_eq!(
                        published.matches("path: other.md#Index").count(),
                        2,
                        "{published}"
                    );
                    None
                }
            };
            fs::remove_dir_all(project.path(".ardent/cache"))?;
            project.sync()?.assert_success();
            assert_eq!(fs::read_to_string(observer)?, saved);
            assert_eq!(fs::read_to_string(providers)?, published);
            if let Some(entry) = moved {
                assert_eq!(fs::read_to_string(destination)?, entry);
            }
            assert_ne!(fs::read(unrelated)?, untouched);
        }
    }
    Ok(())
}

#[test]
fn a_backlink_reattaches_to_the_heading_being_renamed() -> TestResult {
    let project = Project::new()?;
    install_test_view(&project)?;
    project.write("notes.md", "# Temporary\n")?;
    project.write("a.md", "# A\n")?;
    let plan = "# Plan\n\nunique moved plan\n";
    project.write("b.md", plan)?;
    write_view(
        &project,
        "b",
        "b.md#Plan",
        "text: First, link: '@[README.md#Readme]'",
    )?;
    project.sync()?.assert_success();
    project.write("b.md", "# Gone\n")?;
    project.write("notes.md", plan)?;
    write_view(
        &project,
        "a",
        "a.md#A",
        "link: '@[notes.md#Plan]', target: 'README.md#Readme'",
    )?;

    let review = heading_review(&project)?;
    let notes = review["notes"].to_string();
    assert!(
        notes.contains("b.md#Plan") && notes.contains("reattach notes.md#Design"),
        "{notes}"
    );
    publish_heading(&project, &review)?;
    assert!(!project.path(&view("b")).exists());
    let reader = fs::read_to_string(project.path(&view("a")))?;
    let provider = fs::read_to_string(project.path(&view("notes")))?;
    assert!(reader.contains("link-summary: First"), "{reader}");
    assert!(provider.contains("path: notes.md#Design"), "{provider}");
    fs::remove_dir_all(project.path(".ardent/cache"))?;
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(project.path(&view("a")))?, reader);
    assert_eq!(fs::read_to_string(project.path(&view("notes")))?, provider);
    Ok(())
}

#[test]
fn renaming_a_parent_checks_the_recovered_child_owner() -> TestResult {
    for (file, anchor) in [
        ("notes", "notes.md#Design/Renamed"),
        ("other", "other.md#Other/Renamed"),
    ] {
        let project = Project::new()?;
        project.write(
            "notes.md",
            "# Plan\n\nunique parent\n## Child\n\nunique child\n",
        )?;
        write_view(
            &project,
            "notes",
            "notes.md#Plan/Child",
            "note: 'Track child'",
        )?;
        project.sync()?.assert_success();
        if file == "notes" {
            project.write(
                "notes.md",
                "# Plan\n\nunique parent\n## Renamed\n\nunique child\n",
            )?;
        } else {
            project.write("notes.md", "# Plan\n\nunique parent\n")?;
            project.write("other.md", "# Other\n## Renamed\n\nunique child\n")?;
        }

        let review = heading_review(&project)?;
        let notes = review["notes"].to_string();
        assert!(
            notes.contains("notes.md#Plan/Child") && notes.contains(anchor),
            "{notes}"
        );
        publish_heading(&project, &review)?;
        let path = project.path(&view(file));
        let saved = fs::read_to_string(&path)?;
        assert!(saved.contains(anchor), "{saved}");
        fs::remove_dir_all(project.path(".ardent/cache"))?;
        project.sync()?.assert_success();
        assert_eq!(fs::read_to_string(path)?, saved);
    }
    Ok(())
}

#[test]
fn a_reader_already_matching_the_result_leaves_its_providers_alone() -> TestResult {
    let project = Project::new()?;
    install_test_view(&project)?;
    project.write("notes.md", "# Design\n")?;
    project.write("a.md", "# A\n")?;
    project.write("b.md", "# B\n")?;
    project.write("z.md", "# Z\n")?;
    project.write("unrelated.md", "# Old\n\nunique unrelated body\n")?;
    write_view(
        &project,
        "a",
        "a.md#A",
        "text: Reader, file: notes.md, target: 'README.md#Readme', note: 'See @[unrelated.md#Old]'",
    )?;
    write_view(
        &project,
        "b",
        "b.md#B",
        "text: First, link: '@[README.md#Readme]', file: z.md",
    )?;
    project.sync()?.assert_success();
    let reader = project.path(&view("a"));
    let provider = project.path(&view("b"));
    let current = fs::read(&reader)?;
    let stale = fs::read(&provider)?;
    project.write("notes.md", "# Plan\n")?;
    project.write("z.md", "# Update\n")?;

    let review = heading_review(&project)?;
    project.write("a.md", "# A\n\nEdited paragraph\n")?;
    assert_eq!(heading_review(&project)?["digest"], review["digest"]);
    project.write("unrelated.md", "# New\n\nunique unrelated body\n")?;
    assert_eq!(heading_review(&project)?["digest"], review["digest"]);
    let notes = review["notes"].to_string();
    assert!(
        !notes.contains("a.md#A") && !notes.contains("b.md#B"),
        "{notes}"
    );
    publish_heading(&project, &review)?;
    assert_eq!(fs::read(&reader)?, current);
    assert_eq!(fs::read(&provider)?, stale);
    project.sync()?.assert_success();
    assert_ne!(fs::read(&reader)?, current);
    assert!(fs::read_to_string(reader)?.contains("@[unrelated.md#New]"));
    assert!(fs::read_to_string(provider)?.contains("last-label: Update"));
    Ok(())
}

#[test]
fn missing_local_markers_do_not_require_other_outlines() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "# Plan\n")?;
    project.write("other.md", "# Index\n")?;
    project.sync()?.assert_success();
    project.write(
        ".ardent/views/notes.md/comments.yaml",
        "schema: 1
entries:
- anchor: {path: 'notes.md#Plan', fingerprint: '0000000000000000', status: confirmed}
  fields: {note: 'See @[notes.md#NotHere]'}
",
    )?;
    let review = heading_review(&project)?;
    fs::File::create(project.path("huge.md"))?
        .set_len(ardent_format::MAX_SOURCE_BYTES as u64 + 1)?;
    assert_eq!(heading_review(&project)?["digest"], review["digest"]);
    project.write(
        ".ardent/views/other.md/comments.yaml",
        "schema: 1
entries:
- anchor: {path: 'other.md#Index', fingerprint: '0000000000000000', status: confirmed}
  fields: {note: 'See @[notes.md#Design/Absent]'}
",
    )?;
    assert_eq!(heading_review(&project)?["digest"], review["digest"]);
    Ok(())
}

#[test]
fn a_removed_orphan_marker_does_not_move_with_a_parent() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "# Plan\n## Child\n\nunique child\n")?;
    project.write("other.md", "# Index\n\nunique owner\n")?;
    write_view(
        &project,
        "other",
        "other.md#Index",
        "note: 'See @[notes.md#Plan/Child]'",
    )?;
    project.sync()?.assert_success();
    project.write("notes.md", "# Plan\n")?;
    project.sync()?.assert_success();
    let path = project.path(&view("other"));
    let stale = fs::read_to_string(&path)?.replace("See @[notes.md#Plan/Child]", "No links");
    assert!(stale.contains("status: orphan"));
    fs::write(&path, &stale)?;
    project.write("other.md", "# Elsewhere\n\nunrelated replacement\n")?;
    let review = heading_review(&project)?;
    assert!(!review["notes"].to_string().contains("other.md"));
    publish_heading(&project, &review)?;
    assert_eq!(fs::read_to_string(path)?, stale);
    Ok(())
}

#[test]
fn legacy_declarations_need_a_unique_match_across_files() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "# Earlier\n\nunique heading body\n")?;
    project.write("other.md", "# Holder\n\nholder body\n")?;
    write_view(
        &project,
        "other",
        "other.md#Holder",
        "note: 'See @[notes.md#Earlier]'",
    )?;
    project.sync()?.assert_success();
    let path = project.path(&view("other"));
    let stale = fs::read_to_string(&path)?.replace("See @[notes.md#Earlier]", "No links");
    assert!(stale.contains("path: notes.md#Earlier"));
    fs::write(path, stale)?;
    let config = ".ardent/config.yaml";
    let original = "schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties: {target: reference}
    fields: {review.target: '@[notes.md#Earlier]'}
";
    project.write(config, original)?;
    project.write("notes.md", "# Plan\n\nunique heading body\n")?;
    assert!(
        heading_review(&project)?["notes"]
            .to_string()
            .contains("config.yaml")
    );
    project.write("twin.md", "# Twin\n\nunique heading body\n")?;
    let review = heading_review(&project)?;
    assert!(!review["notes"].to_string().contains("config.yaml"));
    publish_heading(&project, &review)?;
    assert_eq!(fs::read_to_string(project.path(config))?, original);
    Ok(())
}

#[test]
fn a_removed_marker_does_not_require_its_cached_target() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "# Plan\n")?;
    project.write("other.md", "# Index\n\nunique index\n")?;
    write_view(
        &project,
        "notes",
        "notes.md#Plan",
        "note: 'See @[other.md#Index]'",
    )?;
    project.sync()?.assert_success();
    let path = project.path(&view("notes"));
    let cached = fs::read_to_string(&path)?.replace("See @[other.md#Index]", "No links");
    assert!(cached.contains("path: other.md#Index"));
    fs::write(&path, &cached)?;
    let review = heading_review(&project)?;
    let huge = project.path("huge.md");
    fs::File::create(&huge)?.set_len(ardent_format::MAX_SOURCE_BYTES as u64 + 1)?;
    assert_eq!(heading_review(&project)?["digest"], review["digest"]);
    fs::remove_file(huge)?;
    publish_heading(&project, &review)?;
    let saved = fs::read_to_string(path)?;
    assert!(
        saved.contains("No links") && !saved.contains("other.md#Index"),
        "{saved}"
    );
    Ok(())
}

#[test]
fn retiring_a_backlink_still_checks_the_rewritten_entry() -> TestResult {
    let project = Project::new()?;
    install_test_view(&project)?;
    project.write("notes.md", "# Plan\n")?;
    project.write("a.md", "# A\n")?;
    project.write("b.md", "# B\n")?;
    project.write("z.md", "# @[README.md#Readme]\n")?;
    write_view(
        &project,
        "a",
        "a.md#A",
        "link: '@[notes.md#Plan]', target: 'README.md#Readme'",
    )?;
    write_view(
        &project,
        "b",
        "b.md#B",
        "text: First, file: z.md, link: '@[a.md#A]', summary-error: Broken",
    )?;
    assert!(project.sync()?.stderr().contains("summary:"));
    project.write("z.md", "# Plain\n")?;
    let provider = project.path(&view("b"));
    let before = fs::read_to_string(&provider)?;
    assert!(before.contains("@[README.md#Readme]"));
    for command in ["preview", "run"] {
        let result = heading_action(&project, &[command])?;
        assert_ne!(result.code(), Some(0));
        let error = result.stderr();
        assert!(
            error.contains("views/b.md/") && error.contains("summary:"),
            "{error}"
        );
        assert_eq!(fs::read_to_string(&provider)?, before);
        assert_eq!(fs::read_to_string(project.path("notes.md"))?, "# Plan\n");
    }

    fs::write(
        &provider,
        before.replace("summary-error: Broken", "target: 'd.md#D'"),
    )?;
    project.write("d.md", "# D\n")?;
    write_view(&project, "d", "d.md#D", "text: Third, link: '@[d.md#D]'")?;
    let review = heading_review(&project)?;
    publish_heading(&project, &review)?;
    let saved = fs::read_to_string(&provider)?;
    assert!(saved.contains("link-summary: Third") && saved.contains("last-label: Plain"));
    let nested = project.path(&view("d"));
    let references = fs::read_to_string(&nested)?;
    assert!(references.contains("refs:"));
    fs::remove_dir_all(project.path(".ardent/cache"))?;
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(provider)?, saved);
    assert_eq!(fs::read_to_string(nested)?, references);
    Ok(())
}

#[test]
fn a_recovered_move_preserves_backlink_order_without_rewriting_the_reader() -> TestResult {
    // The stored summary can also happen to agree with the temporary order.
    for initial in ["First", "Second"] {
        let project = Project::new()?;
        install_test_view(&project)?;
        project.write("notes.md", "# Plan\n")?;
        project.write("a.md", "# A\n")?;
        project.write("b.md", "# Z\n\nunique move\n")?;
        project.write("y.md", "# Y\n")?;
        write_view(
            &project,
            "a",
            "notes.md#Design",
            &format!("text: {initial}, link: '@[README.md#Readme]'"),
        )?;
        write_view(
            &project,
            "b",
            "b.md#Z",
            "text: Second, link: '@[README.md#Readme]'",
        )?;
        write_view(&project, "y", "y.md#Y", "target: 'README.md#Readme'")?;
        project.sync()?.assert_success();

        let reader = project.path(&view("y"));
        let stale = fs::read_to_string(&reader)?;
        assert!(stale.contains(&format!("link-summary: {initial}")));
        let first = project.path(&view("a"));
        fs::write(
            &first,
            fs::read_to_string(&first)?.replace(&format!("text: {initial}"), "text: Updated"),
        )?;
        project.write("b.md", "# B\n")?;
        project.write("z.md", "# Z\n\nunique move\n")?;
        let review = heading_review(&project)?;
        let notes = review["notes"].to_string();
        assert!(
            notes.contains("z.md#Z") && !notes.contains("y.md#Y"),
            "{notes}"
        );
        publish_heading(&project, &review)?;
        assert!(project.path(&view("z")).exists());
        assert!(!project.path(&view("b")).exists());
        assert_eq!(fs::read_to_string(&reader)?, stale);
        project.sync()?.assert_success();
        assert!(fs::read_to_string(reader)?.contains("link-summary: Updated"));
    }
    Ok(())
}

#[test]
fn temporary_backlink_order_leaves_unaffected_entries_alone() -> TestResult {
    let project = Project::new()?;
    install_test_view(&project)?;
    for (file, title) in [
        ("notes", "Plan"),
        ("b", "B"),
        ("x", "X"),
        ("y", "Y"),
        ("z", "Z"),
    ] {
        project.write(&format!("{file}.md"), &format!("# {title}\n"))?;
    }
    write_view(
        &project,
        "a",
        "notes.md#Design",
        "text: First, link: '@[README.md#Readme]'",
    )?;
    write_view(
        &project,
        "z",
        "z.md#Z",
        "text: Second, link: '@[README.md#Readme]', file: notes.md",
    )?;
    for (file, anchor) in [("x", "x.md#X"), ("y", "y.md#Y")] {
        write_view(&project, file, anchor, "target: 'README.md#Readme'")?;
    }
    project.sync()?.assert_success();

    // Moving a to notes briefly puts b first. The outline read then moves b back to z.
    let z = project.path(&view("z"));
    project.write(&view("b"), &fs::read_to_string(&z)?)?;
    fs::remove_file(&z)?;
    let x = project.path(&view("x"));
    let y = project.path(&view("y"));
    let current = fs::read_to_string(&x)?;
    let stale = fs::read_to_string(&y)?.replace("link-summary: First", "link-summary: Stale");
    assert!(current.contains("link-summary: First") && stale.contains("link-summary: Stale"));
    fs::write(&y, &stale)?;
    let review = heading_review(&project)?;
    let notes = review["notes"].to_string();
    assert!(
        !notes.contains("x.md#X") && !notes.contains("y.md#Y"),
        "{notes}"
    );
    publish_heading(&project, &review)?;
    assert!(fs::read_to_string(z)?.contains("last-label: Design"));
    assert_eq!(fs::read_to_string(x)?, current);
    assert_eq!(fs::read_to_string(&y)?, stale);
    project.sync()?.assert_success();
    assert!(fs::read_to_string(y)?.contains("link-summary: First"));
    Ok(())
}

#[test]
fn indirect_outline_read_keeps_the_resolved_move() -> TestResult {
    let project = Project::new()?;
    install_test_view(&project)?;
    project.write("notes.md", "# Plan\n")?;
    project.write("b.md", "# B\n")?;
    project.write("z.md", "# Z\n")?;
    write_view(
        &project,
        "z",
        "z.md#Z",
        "file: notes.md, text: First, link: '@[README.md#Readme]'",
    )?;
    write_view(
        &project,
        "b",
        "b.md#B",
        "text: Second, link: '@[README.md#Readme]'",
    )?;
    write_view(
        &project,
        "README",
        "README.md#Readme",
        "file: notes.md, target: 'README.md#Readme'",
    )?;
    project.sync()?.assert_success();
    let moved = project.path(&view("z"));
    let misplaced = project.path(&view("a"));
    fs::create_dir_all(project.path(".ardent/views/a.md"))?;
    fs::rename(&moved, &misplaced)?;
    let review = heading_review(&project)?;
    let notes = review["notes"].to_string();
    assert!(
        notes.contains("Second") && notes.contains("views/z.md/test-view.yaml"),
        "{review}"
    );
    publish_heading(&project, &review)?;
    assert!(!misplaced.exists());
    let saved = fs::read_to_string(&moved)?;
    assert!(saved.contains("last-label: Design"), "{saved}");
    let observer = project.path(&view("README"));
    let expected = fs::read_to_string(&observer)?;
    assert!(expected.contains("link-summary: Second"), "{expected}");
    fs::remove_dir_all(project.path(".ardent/cache"))?;
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(observer)?, expected);
    assert_eq!(fs::read_to_string(moved)?, saved);
    Ok(())
}

#[test]
fn repaired_ids_keep_the_approved_backlink_order() -> TestResult {
    let project = Project::new()?;
    install_test_view(&project)?;
    project.write("notes.md", "# Plan\n")?;
    project.sync()?.assert_success();
    for (file, label) in [("a", "First"), ("b", "Second"), ("c", "Third")] {
        write_view(
            &project,
            file,
            "notes.md#Design",
            &format!("text: {label}, link: '@[README.md#Readme]'"),
        )?;
    }
    write_view(
        &project,
        "README",
        "README.md#Readme",
        "target: 'README.md#Readme', link: '@[notes.md#Plan]'",
    )?;
    let review = heading_review(&project)?;
    for _ in 0..3 {
        assert_eq!(heading_review(&project)?, review);
    }
    publish_heading(&project, &review)?;
    let observer = project.path(&view("README"));
    let expected = fs::read_to_string(&observer)?;
    assert!(expected.contains("link-summary:"), "{expected}");
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(observer)?, expected);
    Ok(())
}

#[test]
fn foreign_paths_in_a_rewritten_entry_resolve_before_plugin_activation() -> TestResult {
    let project = Project::new()?;
    install_test_view(&project)?;
    project.write("notes.md", "# Plan\n")?;
    project.write("other.md", "# Old\n\nunique index body\n")?;
    project.write("b.md", "# B\n\nunique owner\n")?;
    let original = ".ardent/views/b.md/comments.yaml";
    project.write(original, "schema: 1\nentries:\n- anchor: {path: 'b.md#B', fingerprint: '0000000000000000', status: confirmed}\n  fields: {note: 'See @[notes.md#Plan] and @[other.md#Old]'}\n")?;
    project.sync()?.assert_success();
    project.write("other.md", "# Index\n\nunique index body\n")?;
    project.write("b.md", "# Gone\n")?;
    project.write("z.md", "# B\n\nunique owner\n")?;
    let review = heading_review(&project)?;
    let notes = review["notes"].to_string();
    assert!(
        notes.contains("z.md#B") && notes.contains("@[other.md#Index]"),
        "{notes}"
    );
    write_view(&project, "b", "b.md#Gone", "text: Unrelated")?;
    assert_eq!(heading_review(&project)?, review);
    publish_heading(&project, &review)?;
    assert!(!project.path(original).exists());
    let moved = project.path(".ardent/views/z.md/comments.yaml");
    let saved = fs::read_to_string(&moved)?;
    assert!(saved.contains("@[notes.md#Design] and @[other.md#Index]"));
    fs::remove_dir_all(project.path(".ardent/cache"))?;
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(moved)?, saved);
    Ok(())
}

#[test]
fn unrelated_plugin_activation_and_summary_failure_keep_approval() -> TestResult {
    let project = Project::new()?;
    install_test_view(&project)?;
    project.write("notes.md", "# Plan\n## Child\n")?;
    project.write("a.md", "# A\n")?;
    project.sync()?.assert_success();
    let review = heading_review(&project)?;
    write_view(&project, "a", "a.md#A", "text: Plain")?;
    assert_eq!(heading_review(&project)?, review);
    write_view(
        &project,
        "a",
        "a.md#A",
        "text: Cycle, link: '@[README.md#Readme]', summary-target: 'README.md#Readme'",
    )?;
    let error = project.sync()?.stderr();
    assert!(
        error.contains("backlink summaries did not converge"),
        "{error}"
    );
    let unrelated = project.path(&view("a"));
    let saved = fs::read(&unrelated)?;
    // This missing anchor has the same fingerprint as Plan.
    let comment = ".ardent/views/missing.md/comments.yaml";
    let stored = "schema: 1\nentries:\n- anchor: {path: 'missing.md#Old', fingerprint: '2bc74ace523e7329', status: confirmed}\n  fields: {note: Unrelated}\n";
    project.write(comment, stored)?;
    assert_eq!(heading_review(&project)?, review);
    publish_heading(&project, &review)?;
    assert_eq!(fs::read(unrelated)?, saved);
    assert_eq!(fs::read_to_string(project.path(comment))?, stored);
    Ok(())
}

#[test]
fn an_unrelated_summary_failure_is_local_even_in_a_rewritten_view() -> TestResult {
    for (spare, approved) in [("a", false), ("b", false), ("a", true), ("b", true)] {
        let project = Project::new()?;
        install_test_view(&project)?;
        project.write("notes.md", "# Plan\n")?;
        project.write("a.md", "# A\n# Spare\n")?;
        project.write("b.md", "# Spare\n")?;
        write_view(
            &project,
            "a",
            "a.md#A",
            "text: Active, link: '@[notes.md#Plan]'",
        )?;
        let path = project.path(&view(spare));
        let header = if spare == "a" {
            fs::read_to_string(&path)?
        } else {
            "schema: 1\nentries:\n".into()
        };
        project.write(&view(spare), &format!("{header}- anchor: {{path: '{spare}.md#Spare', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{text: Loop, link: '@[README.md#Readme]', summary-target: 'README.md#Readme'}}\n"))?;
        let error = project.sync()?.stderr();
        assert!(
            error.contains("backlink summaries did not converge"),
            "{error}"
        );
        if spare == "a" && approved {
            // Force the failing entry to get a new ID and move ahead of the changed entry.
            let mut shared = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
            shared
                .entries
                .sort_by_key(|entry| entry.anchor.link.path.clone());
            shared.entries[0].id = Some("zzzzzzzzzz".into());
            shared.entries[1].id = None;
            fs::write(&path, yaml::to_string(&shared)?)?;
        }
        let saved = fs::read_to_string(&path)?;
        if approved {
            let mut review = heading_review(&project)?;
            let notes = review["notes"].to_string();
            assert_eq!(notes.contains("Spare"), spare == "a", "{review}");
            assert!(!notes.contains("Loop"), "{review}");
            if spare == "a" {
                assert!(
                    notes.contains("assign ID") && notes.contains("move to position 1"),
                    "{review}"
                );
            }
            let edited = saved.replace("Loop", "Updated");
            fs::write(&path, &edited)?;
            if spare == "a" {
                assert_stale_heading(&project, &review)?;
                assert_eq!(fs::read_to_string(&path)?, edited);
                review = heading_review(&project)?;
            }
            publish_heading(&project, &review)?;
            let published = fs::read_to_string(&path)?;
            if spare == "a" {
                let shared = ViewFile::from_yaml(&published)?;
                assert_eq!(shared.entries[0].anchor.link.path, "a.md#Spare");
                assert!(shared.entries[0].id.is_some());
                assert!(published.contains("Updated"));
            } else {
                assert_eq!(published, edited);
            }
        } else {
            heading_action(&project, &["run"])?.assert_success();
            let published = fs::read_to_string(&path)?;
            assert!(published.contains("Loop"));
            if spare == "b" {
                assert_eq!(published, saved);
            }
        }
        assert!(fs::read_to_string(project.path(&view("a")))?.contains("@[notes.md#Design]"));
    }
    Ok(())
}

#[test]
fn affected_entry_cannot_read_a_failed_summary_through_another_summary() -> TestResult {
    let project = Project::new()?;
    install_test_view(&project)?;
    project.write("notes.md", "# Plan\n")?;
    project.write("a.md", "# A\n")?;
    project.write("b.md", "# B\n")?;
    project.write("c.md", "# C\n")?;
    write_view(
        &project,
        "a",
        "a.md#A",
        "text: Broken, link: '@[README.md#Readme]', summary-error: fail",
    )?;
    write_view(
        &project,
        "b",
        "b.md#B",
        "text: Middle, link: '@[a.md#A]', summary-target: 'README.md#Readme'",
    )?;
    write_view(
        &project,
        "c",
        "c.md#C",
        "target: 'a.md#A', link: '@[notes.md#Plan]'",
    )?;
    assert!(project.sync()?.stderr().contains("summary:"));
    for command in ["preview", "run"] {
        let result = heading_action(&project, &[command])?;
        assert_ne!(result.code(), Some(0));
        assert!(
            result.stderr().contains("views/a.md/test-view.yaml"),
            "{}",
            result.stderr()
        );
    }
    assert_eq!(fs::read_to_string(project.path("notes.md"))?, "# Plan\n");
    Ok(())
}

#[test]
fn a_checkbox_swap_keeps_both_deadlines_and_an_incoming_reference() -> TestResult {
    swap_checkboxes("- [x] Hang shelf")?;
    swap_checkboxes("- [ ] Buy paint")
}

fn swap_checkboxes(second: &str) -> TestResult {
    let project = Project::new()?;
    let file = "notes.md";
    let view = ".ardent/views/notes.md/markdown-task.yaml";
    let incoming = ".ardent/views/README.md/cross-references.yaml";
    let one = "notes.md#list.1/item.1";
    let two = "notes.md#list.1/item.2";
    project.write(file, &format!("- [ ] Buy paint\n{second}\n"))?;
    let observer = ".ardent/views/docs/spec.md/test-view.yaml";
    install_test_view(&project)?;
    project.write(observer, &format!("schema: 1\nentries:\n  - anchor: {{path: 'docs/spec.md', fingerprint: '0000000000000000', status: confirmed}}\n    fields: {{target: '{one}'}}\n  - anchor: {{path: 'docs/spec.md', fingerprint: '0000000000000000', status: confirmed}}\n    fields: {{target: '{two}'}}\n"))?;
    project.write(view, &format!(
        "schema: 1\nentries:\n  - id: 4k2m9qx7tb\n    anchor: {{path: '{one}', fingerprint: '0000000000000000', status: confirmed}}\n    fields: {{deadline: '2027-01-03'}}\n  - id: m3tz8e5kdp\n    anchor: {{path: '{two}', fingerprint: '0000000000000000', status: confirmed}}\n    fields: {{deadline: '2027-02-14'}}\n"
    ))?;
    project.write(incoming, &format!(
        "schema: 1\nentries:\n  - anchor: {{path: 'README.md#Readme', fingerprint: '0000000000000000', status: confirmed}}\n    fields: {{note: 'Buy paint: @[{one}]'}}\n"
    ))?;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let check_metadata = {
        use rustix::fs::{XattrFlags, getxattr, setxattr};
        let path = project.path(view);
        let name = "user.ardent-test";
        setxattr(&path, name, b"saved", XattrFlags::empty())?;
        move || -> TestResult {
            let mut buffer = [0; 32];
            let length = getxattr(&path, name, &mut buffer[..])?;
            assert_eq!(&buffer[..length], b"saved");
            Ok(())
        }
    };
    project.sync()?.assert_success();
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    check_metadata()?;
    let assert_backlink = |target: &str| -> TestResult {
        let observed = ViewFile::from_yaml(&fs::read_to_string(project.path(observer))?)?;
        let targets = observed
            .entries
            .iter()
            .filter(|e| e.fields.contains_key("link-summary"))
            .map(|e| &e.fields["target"])
            .collect::<Vec<_>>();
        assert_eq!(targets, [&FieldValue::Text(target.to_owned())]);
        Ok(())
    };
    assert_backlink(one)?;
    let original_source = fs::read(project.path(file))?;
    let original_view = fs::read(project.path(view))?;
    let original_links = fs::read(project.path(incoming))?;
    let moved = common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
        .current_dir(project.root())
        .args(["action", "run", two, "move-node", "before", one])
        .output()?;
    assert!(
        moved.status.success(),
        "{}",
        String::from_utf8_lossy(&moved.stderr)
    );
    assert_result(&project, moved.stdout, one)?;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    check_metadata()?;
    // Reproduce an interruption after publishing the source and deadline view, but before incoming links.
    let hash = ardent_core::structure::content_hash;
    let mut record = serde_json::json!({
        "schema": 1,
        "file": file,
        "source": {"before": hash(&original_source), "after": hash(&fs::read(project.path(file))?)},
        "paths": {(one): two, (two): one},
        "views": {
            "views/notes.md/markdown-task.yaml": {"before": hash(&original_view), "after": hash(&fs::read(project.path(view))?)},
            "views/README.md/cross-references.yaml": {"before": hash(&original_links), "after": hash(&fs::read(project.path(incoming))?)}
        }
    });
    let source_path = project.path(file);
    let unchanged_bytes = original_source == fs::read(&source_path)?;
    if unchanged_bytes {
        let handle = fs::File::open(&source_path)?;
        #[cfg(unix)]
        let (volume, index) = {
            use std::os::unix::fs::MetadataExt;
            let metadata = handle.metadata()?;
            (metadata.dev(), metadata.ino())
        };
        #[cfg(windows)]
        let (volume, index) = {
            let info = winapi_util::file::information(&handle)?;
            (info.volume_serial_number(), info.file_index())
        };
        let id = serde_json::json!({"volume": volume, "index": index});
        record["identities"] = serde_json::json!({"before": id, "after": id});
    }
    fs::write(project.path(incoming), &original_links)?;
    if !unchanged_bytes {
        let config = fs::read(project.path(".ardent/config.yaml"))?;
        let mut malformed = record.clone();
        malformed["config"] = serde_json::json!({"before": hash(&config), "after": hash(&config)});
        project.write(".ardent/.pending-reorder.yaml", &malformed.to_string())?;
        assert!(!project.sync()?.0.status.success());
        assert_eq!(fs::read(project.path(incoming))?, original_links);
    }
    project.write(".ardent/.pending-reorder.yaml", &record.to_string())?;
    fs::remove_dir_all(project.path(".ardent/cache"))?;
    if unchanged_bytes {
        let backup = project.path("published-source");
        fs::rename(&source_path, &backup)?;
        let missing = project.sync()?;
        assert!(!missing.0.status.success());
        assert!(missing.stderr().contains(file), "{}", missing.stderr());
        assert_eq!(fs::read(project.path(incoming))?, original_links);
        assert!(project.path(".ardent/.pending-reorder.yaml").exists());
        fs::write(&source_path, &original_source)?;
        let failed = project.sync()?;
        assert!(!failed.0.status.success());
        assert!(failed.stderr().contains(file), "{}", failed.stderr());
        assert_eq!(fs::read(project.path(incoming))?, original_links);
        assert!(project.path(".ardent/.pending-reorder.yaml").exists());
        fs::rename(backup, &source_path)?;
    }
    project.sync()?.assert_success();
    assert!(!project.path(".ardent/.pending-reorder.yaml").exists());
    let saved = ViewFile::from_yaml(&fs::read_to_string(project.path(view))?)?;
    for (id, path, deadline) in [
        ("4k2m9qx7tb", two, "2027-01-03"),
        ("m3tz8e5kdp", one, "2027-02-14"),
    ] {
        let entry = saved
            .entries
            .iter()
            .find(|e| e.id.as_deref() == Some(id))
            .ok_or("lost entry")?;
        assert_eq!(entry.anchor.link.path, path);
        assert_eq!(entry.fields["deadline"], FieldValue::Text(deadline.into()));
    }
    let links = ViewFile::from_yaml(&fs::read_to_string(project.path(incoming))?)?;
    assert_eq!(
        links.entries[0].fields["note"],
        FieldValue::Text(format!("Buy paint: @[{two}]"))
    );
    assert_eq!(links.entries[0].refs[0].path, two);
    assert_backlink(two)?;
    assert_eq!(
        fs::read_to_string(project.path(file))?,
        format!("{second}\n- [ ] Buy paint\n")
    );
    Ok(())
}

#[test]
fn tuple_field_restrictions_follow_the_displaced_field() -> TestResult {
    let project = Project::new()?;
    let file = "pair.rs";
    let view = ".ardent/views/pair.rs/@tags.yaml";
    let one = "pair.rs#struct Pair/field.1";
    let two = "pair.rs#struct Pair/field.2";
    project.write(file, "struct Pair(u8, bool);\n")?;
    project.write(view, &format!("schema: 1\nentries:\n- anchor: {{path: '{one}', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{disabled-actions: [move-node]}}\n"))?;
    project.sync()?.assert_success();
    let action = |from: &str, side: &str, to: &str| {
        common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .current_dir(project.root())
            .args(["action", "run", from, "move-node", side, to])
            .output()
    };
    let moved = action(two, "before", one)?;
    assert!(
        moved.status.success(),
        "{}",
        String::from_utf8_lossy(&moved.stderr)
    );
    assert_result(&project, moved.stdout, one)?;
    project.sync()?.assert_success();
    let saved = ViewFile::from_yaml(&fs::read_to_string(project.path(view))?)?;
    assert_eq!(saved.entries[0].anchor.link.path, two);
    assert_eq!(
        saved.entries[0].fields["disabled-actions"],
        FieldValue::Texts(vec!["move-node".into()])
    );
    assert!(!action(two, "before", one)?.status.success());
    let identity = same_file::Handle::from_path(project.path(file))?;
    let already_first = action(one, "before", two)?;
    assert!(
        already_first.status.success(),
        "{}",
        String::from_utf8_lossy(&already_first.stderr)
    );
    assert_result(&project, already_first.stdout, one)?;
    assert_eq!(identity, same_file::Handle::from_path(project.path(file))?);
    Ok(())
}

#[test]
fn action_revision_detects_new_incoming_references_in_an_unrelated_view() -> TestResult {
    let project = Project::new()?;
    project.write("one.md", "- a\n- b\n")?;
    project.write("other.md", "# Other\n")?;
    let path = ".ardent/views/other.md/notes.yaml";
    let view = |reference: &str| {
        format!(
            "schema: 1\nentries:\n- anchor: {{path: 'other.md', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{note: \"@[{reference}#list.1/item.1]\"}}\n"
        )
    };
    let revision = || -> Result<String, Box<dyn std::error::Error>> {
        let output = common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .current_dir(project.root())
            .args(["action", "list", "--with-revision", "one.md#list.1/item.1"])
            .output()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(String::from_utf8(output.stdout)?
            .lines()
            .next()
            .ok_or("missing revision")?
            .to_owned())
    };
    project.write(path, &view("two.md"))?;
    let original = revision()?;
    let index = project.path(".ardent/cache/verified/views/position-sources-v1.json");
    assert!(!index.exists(), "action discovery must be read-only");
    project.sync()?.assert_success();
    assert!(index.is_file());
    assert_eq!(original, revision()?);
    // The change is the same size and can arrive via replacement. YAML escapes must also resolve.
    let replacement = project.path("replacement");
    fs::write(&replacement, view("one.md"))?;
    fs::rename(replacement, project.path(path))?;
    let referenced = revision()?;
    assert_ne!(original, referenced);
    fs::remove_file(&index)?;
    project.write(path, &view(r"o\x6Ee.md"))?;
    assert_eq!(referenced, revision()?);
    project.write(path, &view("two.md"))?;
    assert_eq!(original, revision()?);
    Ok(())
}

#[test]
fn recover_an_older_reorder_that_treated_a_fixed_string_as_a_reference() -> TestResult {
    use ardent_core::structure;

    let project = Project::new()?;
    let first = "list.md#list.1/item.1";
    let second = "list.md#list.1/item.2";
    let file = "list.md";
    let after = "- Second\n- First\n";
    project.write(file, after)?;
    project.write(".ardent/config.yaml", &format!(
        "schema: 1\nformats: {{markdown: {{}}}}\ntag-definitions:\n  review:\n    color: '#334455'\n    properties:\n      label: {{type: string, allowed-values: ['@[{first}]', '@[{second}]']}}\n"
    ))?;
    let sidecar = "views/README.md/@tags.yaml";
    let path = format!(".ardent/{sidecar}");
    let before = format!(
        "schema: 1\nentries:\n- anchor: {{path: 'README.md#Readme', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{tags: [review], review.label: '@[{first}]'}}\n"
    );
    project.write(&path, &before)?;
    let mut expected = ViewFile::from_yaml(&before)?;
    let saved = FieldValue::Text(format!("@[{second}]"));
    expected.entries[0]
        .fields
        .insert("review.label".into(), saved.clone());
    let hash = structure::content_hash;
    let journal = ".ardent/.pending-reorder.yaml";
    let record = serde_json::json!({
        "schema": 1, "file": file,
        "source": {"before": hash(b"- First\n- Second\n"), "after": hash(after.as_bytes())},
        "paths": {(first): second, (second): first},
        "views": {(sidecar): {"before": hash(before.as_bytes()), "after": hash(yaml::to_string(&expected)?.as_bytes())}}
    });
    project.write(journal, &record.to_string())?;
    project.sync()?.assert_success();
    assert!(!project.path(journal).exists());
    let recovered = ViewFile::from_yaml(&fs::read_to_string(project.path(&path))?)?;
    assert_eq!(recovered.entries[0].fields["review.label"], saved);
    Ok(())
}

#[test]
fn sync_recovers_a_schema_one_property_edit_without_a_source_move() -> TestResult {
    use ardent_core::structure;

    let project = Project::new()?;
    let config = ".ardent/config.yaml";
    let view = "views/notes.md/@tags.yaml";
    let journal = ".ardent/.pending-reorder.yaml";
    let before = "schema: 1\nformats: {markdown: {}}\n";
    let after = format!("{before}exclude: [out]\n");
    project.write(config, before)?;
    project.write("notes.md", "# Notes\n")?;
    let sidecar = "schema: 1\nentries:\n  - anchor: {path: notes.md, fingerprint: '0000000000000000', status: confirmed}\n    fields: {system.root.description: preserved}\n";
    let mut record = serde_json::json!({
        "schema": 1,
        "writes": {
            "config.yaml": {"before": structure::content_hash(before.as_bytes()), "after": after},
            (view): {"after": sidecar}
        }
    });
    record["paths"] = serde_json::json!({});
    project.write(journal, &record.to_string())?;
    assert!(!project.sync()?.0.status.success());
    assert_eq!(fs::read_to_string(project.path(config))?, before);
    assert!(!project.path(".ardent").join(view).exists());
    record
        .as_object_mut()
        .ok_or("expected a record")?
        .remove("paths");
    project.write(journal, &record.to_string())?;
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(project.path(config))?, after);
    assert!(fs::read_to_string(project.path(".ardent").join(view))?.contains("preserved"));
    assert!(!project.path(journal).exists());
    project.sync()?.assert_success();
    Ok(())
}

#[test]
fn renaming_a_source_moves_the_complete_view_and_preserves_every_id() -> TestResult {
    let project = Project::new()?;
    let old = ".ardent/views/before.md/comments.yaml";
    let new = ".ardent/views/after.md/comments.yaml";
    project.write("before.md", "# Heading\n")?;
    let mut text = String::from("schema: 1\nentries:\n");
    for id in 0..64 {
        text.push_str(&format!("  - anchor: {{path: 'before.md#Heading', fingerprint: '0000000000000000', status: confirmed}}\n    fields: {{text: 'comment {id}'}}\n"));
    }
    project.write(old, &text)?;
    project.sync()?.assert_success();
    let original = fs::read_to_string(project.path(old))?;
    fs::rename(project.path("before.md"), project.path("after.md"))?;
    project.sync()?.assert_success();
    assert!(!project.path(old).exists());
    let saved = fs::read_to_string(project.path(new))?;
    let before = ViewFile::from_yaml(&original)?;
    let after = ViewFile::from_yaml(&saved)?;
    assert_eq!(after.entries.len(), 64);
    for (old, new) in before.entries.iter().zip(&after.entries) {
        assert_eq!(old.id, new.id);
        assert_eq!(old.fields, new.fields);
        assert_eq!(new.anchor.link.path, "after.md#Heading");
    }
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(project.path(new))?, saved);
    Ok(())
}
