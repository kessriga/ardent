use super::{
    ActionId, ActionPreview, Plan, PreviewRequest, Project, format_project, fs, io, json,
    structure, sync,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const OLD: &str = "notes.md#Plan";
const NEW: &str = "notes.md#Design";
const SOURCE: &[u8] = b"# Plan\n## Child\n";
const CONFIG: &str = ".ardent/config.yaml";
const TAGS: &str = ".ardent/views/notes.md/@tags.yaml";
const LINKS: &str = ".ardent/views/other.md/links.yaml";

fn request() -> PreviewRequest {
    PreviewRequest {
        verb: ActionId::SetProperty,
        arguments: vec!["name".into(), "Design".into()],
        initialization: vec![],
        scope: None,
    }
}

fn fixture() -> io::Result<(tempfile::TempDir, Project)> {
    let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
    let root = dir.path();
    let other = b"# Index\n# Neighbor\n";
    fs::write(root.join("other.md"), other)?;
    let fingerprint = |file, bytes: &[u8]| -> io::Result<String> {
        Ok(project.agent_outline(file, bytes, &|| true)?.0.nodes[1]
            .fingerprint
            .clone())
    };
    fs::write(
        root.join(CONFIG),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      priority: integer
      label: {type: string, allowed-values: ['@[notes.md#Plan]']}
      target: reference
    fields: {review.target: '@[notes.md#Plan/Child]'}
"#,
    )?;
    for (name, file, bytes, path, id, fields) in [
        (
            TAGS,
            "notes.md",
            SOURCE,
            OLD,
            "4k2m9qx7tb",
            "tags: [review], review.priority: 3, review.label: '@[notes.md#Plan]'",
        ),
        (
            LINKS,
            "other.md",
            other.as_slice(),
            "other.md#Index",
            "5k2m9qx7tb",
            "note: 'See @[notes.md#Plan]'",
        ),
    ] {
        fs::create_dir_all(root.join(name).parent().expect("view directory"))?;
        let fp = fingerprint(file, bytes)?;
        fs::write(
            root.join(name),
            format!(
                "schema: 1\nentries:\n- id: {id}\n  created: 2026-11-29T08:00:00Z\n  anchor: {{path: '{path}', fingerprint: '{fp}', status: confirmed}}\n  fields: {{{fields}}}\n"
            ),
        )?;
    }
    Ok((dir, project))
}

fn snapshot(root: &Path) -> io::Result<Vec<String>> {
    ["notes.md", CONFIG, TAGS, LINKS]
        .map(|file| fs::read_to_string(root.join(file)))
        .into_iter()
        .collect()
}

fn resync(root: &Path) -> io::Result<()> {
    let report = sync::run(root).map_err(|error| io::Error::other(error.to_string()))?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    Ok(())
}

#[test]
fn direct_and_reviewed_publish_the_same_heading_and_incoming_references() -> io::Result<()> {
    let mut outcomes = Vec::new();
    for reviewed in [false, true] {
        let (dir, project) = fixture()?;
        let root = dir.path();
        resync(root)?;
        let before = snapshot(root)?;
        let mut selected = project.select(OLD, None, None)?;
        let ActionPreview::Complete {
            node_path,
            notes,
            digest,
            replacements,
            ..
        } = selected.public_preview(OLD, &request(), &|| true)?
        else {
            return Err(io::Error::other("expected a complete heading rename"));
        };
        assert_eq!(node_path, NEW);
        assert_eq!(replacements.len(), 1);
        for effect in [
            NEW,
            "review.priority",
            "3",
            "review",
            "other.md#Index",
            "links.yaml",
            "config.yaml",
        ] {
            assert!(
                notes.iter().any(|note| note.contains(effect)),
                "{effect} missing from {notes:?}"
            );
        }
        assert!(selected.preview_action(OLD, &request(), &|| false).is_err());
        selected.finish_review()?;
        assert_eq!(snapshot(root)?, before);
        resync(root)?;
        let plan = serde_json::from_value::<Plan>(json!({"steps":[
            {"reason":"Rename heading","verb":"set-property","target":{"node_path":OLD},"arguments":["name","Design"]}
        ]}))?;
        let mut observed = BTreeMap::from([("notes.md".into(), structure::content_hash(SOURCE))]);
        let plan = plan.review(&project, &mut observed, &|| true)?;
        for note in notes {
            assert!(plan.review_steps()[0].details.contains(&note));
        }
        let selected = project.select(OLD, None, None)?;
        let (result, _, _) = selected.commit(&project, |selected| {
            if reviewed {
                selected.confirmed_action(OLD, &request(), &digest, &|| true)
            } else {
                selected
                    .preview_action(OLD, &request(), &|| true)?
                    .require_complete()
            }
        })?;
        assert_eq!(result.node_path, NEW);
        assert!(result.refresh_error.is_none(), "{:?}", result.refresh_error);
        let after = snapshot(root)?;
        assert_eq!(after[0], "# Design\n## Child\n");
        assert!(after[1].contains("notes.md#Design/Child"));
        for value in ["4k2m9qx7tb", NEW, "@[notes.md#Plan]", "review.priority: 3"] {
            assert!(after[2].contains(value), "{}", after[2]);
        }
        assert!(after[3].contains("5k2m9qx7tb") && after[3].contains(NEW));
        assert!(
            project
                .select(NEW, None, None)?
                .confirmed_action(NEW, &request(), &digest, &|| true)
                .is_err()
        );
        fs::remove_dir_all(root.join(".ardent/cache"))?;
        resync(root)?;
        let index = fs::read_to_string(root.join(".ardent/cache/backlinks.yaml"))?;
        let links: serde_json::Value =
            ardent_core::yaml::read(&index, 1).map_err(io::Error::other)?;
        assert!(
            links["targets"][NEW]
                .as_array()
                .is_some_and(|links| links.iter().any(|link| link["file"] == "other.md"
                    && link["view"] == "links"
                    && link["link"] == "ref")),
            "{index}"
        );
        assert_eq!(snapshot(root)?, after);
        outcomes.push(after);
    }
    assert_eq!(outcomes[0], outcomes[1]);
    Ok(())
}

fn attempt(
    project: &Project,
    reviewed: bool,
    after_prepare: impl FnOnce(&mut sync::actions::PreparedEdit) -> io::Result<()>,
) -> io::Result<()> {
    let mut selected = project.select(OLD, None, None)?;
    let digest = if reviewed {
        let ActionPreview::Complete { digest, .. } =
            selected.public_preview(OLD, &request(), &|| true)?
        else {
            return Err(io::Error::other("missing review"));
        };
        Some(digest)
    } else {
        None
    };
    let (result, _, _) = selected.commit(project, |selected| {
        let mut edit = if let Some(digest) = digest {
            selected.confirmed_action(OLD, &request(), &digest, &|| true)?
        } else {
            selected
                .preview_action(OLD, &request(), &|| true)?
                .require_complete()?
        };
        after_prepare(&mut edit)?;
        Ok(edit)
    })?;
    assert_eq!(result.node_path, NEW);
    assert!(result.refresh_error.is_none(), "{:?}", result.refresh_error);
    Ok(())
}

fn settled(root: &Path) -> io::Result<()> {
    sync::creation_store::require_settled(root)?;
    assert!(!root.join(".ardent/.pending-reorder.yaml").exists());
    for _ in 0..2 {
        resync(root)?;
        assert_eq!(fs::read(root.join("notes.md"))?, SOURCE);
    }
    Ok(())
}

#[test]
fn rejects_stale_replacements_and_new_incoming_references_but_keeps_unrelated_edits()
-> io::Result<()> {
    for reviewed in [false, true] {
        let (dir, project) = fixture()?;
        let root = dir.path();
        resync(root)?;
        for path in [TAGS, LINKS, CONFIG, ".ardent/views/other.md/more.yaml"] {
            let location = root.join(path);
            let original = fs::read_to_string(&location).ok();
            let text = if let Some(before) = &original {
                format!("{before}\n# another editor\n")
            } else {
                fs::read_to_string(root.join(LINKS))?.replace("5k2m9qx7tb", "6k2m9qx7tb")
            };
            let mut external = Vec::new();
            let err = attempt(&project, reviewed, |_| {
                fs::write(&location, &text)?;
                external = snapshot(root)?;
                Ok(())
            })
            .expect_err("the replacement set changed");
            assert!(
                err.to_string()
                    .contains(location.file_name().expect("file").to_str().expect("utf8")),
                "{err}"
            );
            assert_eq!(snapshot(root)?, external);
            assert_eq!(fs::read_to_string(&location)?, text);
            settled(root)?;
            match original {
                Some(bytes) => fs::write(&location, bytes)?,
                None => fs::remove_file(&location)?,
            }
        }
        let external = root.join(".ardent/views/other.md/unrelated.yaml");
        attempt(&project, reviewed, |_| {
            fs::write(&external, "schema: 1\nentries: []\n")
        })?;
        assert_eq!(fs::read(root.join("notes.md"))?, b"# Design\n## Child\n");
    }
    Ok(())
}

#[test]
fn closing_window_discards_the_staged_receipt_and_a_different_candidate_cannot_publish()
-> io::Result<()> {
    use ardent_eval::predicates::TEST_CLOCK;
    for reviewed in [false, true] {
        let (dir, project) = fixture()?;
        let root = dir.path();
        let config = fs::read_to_string(root.join(CONFIG))?
            + r#"tag-extensions:
  markdown.heading:
    preconditions:
      set-property:
        - name: window
          formula: 'now < "2026-12-18T00:00:00+00:00"'
          message: Rename window closed
"#;
        fs::write(root.join(CONFIG), config)?;
        resync(root)?;
        for expired in [true, false] {
            let before = snapshot(root)?;
            TEST_CLOCK.set(Some(
                "2026-12-17T23:59:59+00:00[UTC]".parse().expect("before"),
            ));
            let result = attempt(&project, reviewed, |edit| {
                if expired {
                    sync::actions::BEFORE_HEADING_WRITE.set(Some(Box::new(|| {
                        TEST_CLOCK.set(Some(
                            "2026-12-18T00:00:00+00:00[UTC]".parse().expect("deadline"),
                        ));
                        Ok(())
                    })));
                } else {
                    edit.bytes.push(b'!');
                }
                Ok(())
            });
            TEST_CLOCK.set(None);
            let error = result.expect_err("the last check must reject");
            let expected = if expired {
                "Rename window closed"
            } else {
                "Staged files"
            };
            assert!(error.to_string().contains(expected), "{error}");
            assert_eq!(snapshot(root)?, before);
            settled(root)?;
        }
    }
    Ok(())
}

#[test]
fn command_checks_only_changed_owners_and_direct_edits_can_repair_in_steps() -> io::Result<()> {
    for (name, owner) in [
        ("Plan", OLD),
        ("Index", "other.md#Index"),
        ("Child", "notes.md#Plan/Child"),
        ("Neighbor", ""),
    ] {
        let (dir, project) = fixture()?;
        let root = dir.path();
        let config = fs::read_to_string(root.join(CONFIG))?
            + &format!(
                r#"tag-extensions:
  markdown.heading:
    invariants:
      - {{name: title, formula: 'node.name != "{name}"', message: Change the title}}
"#
            );
        fs::write(root.join(CONFIG), config)?;
        let mut selection = project.select(OLD, None, None)?;
        let direct = selection
            .preview_action(OLD, &request(), &|| true)?
            .require_complete()?;
        let command = selection.test_heading_command(OLD, "Design");
        if owner.is_empty() {
            assert_ne!(command?.candidate_digest(), direct.candidate_digest());
        } else {
            let error = command.err().expect("invalid owner");
            assert!(
                error.to_string().contains(owner) && error.to_string().contains("Change the title"),
                "{error}"
            );
        }
        selection.finish_review()?;
        attempt(&project, true, |_| Ok(()))?;
    }
    Ok(())
}

#[test]
fn invalid_declaration_blocks_the_command_but_not_property_editing() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let root = dir.path();
    let config = fs::read_to_string(root.join(CONFIG))?.replace(
        "    properties:",
        r#"    invariants:
      - {name: ready, formula: 'type(entity) != ardent.Tag', message: Review is not ready}
    properties:"#,
    );
    fs::write(root.join(CONFIG), config)?;
    let mut selected = project.select(OLD, None, None)?;
    let error = selected
        .test_heading_command(OLD, "Design")
        .err()
        .expect("invalid declaration owner");
    assert!(
        error.to_string().contains("#review") && error.to_string().contains("Review is not ready"),
        "{error}"
    );
    selected.finish_review()?;
    attempt(&project, false, |_| Ok(()))
}

#[test]
fn actual_reference_reads_and_skipped_rule_branches() -> io::Result<()> {
    for reviewed in [false, true] {
        let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
        let root = dir.path();
        for file in ["a.md", "unused.md"] {
            fs::write(root.join(file), "# Target\n")?;
        }
        fs::write(
            root.join(CONFIG),
            r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      link: {type: reference, formula: '"@[a.md#Target]"'}
      unused: {type: reference, formula: '"@[unused.md#Target]"'}
      ready: {type: boolean, formula: 'has(entity.properties.link)'}
    preconditions:
      set-property:
        - {name: active, formula: 'entity.properties.ready || (false && has(entity.properties.unused))', message: Need a live target}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
        )?;
        let ignore = root.join(".gitignore");
        let path = ignore.clone();
        let error = attempt(&project, reviewed, |_| {
            sync::actions::AFTER_HEADING_SCAN
                .set(Some(Box::new(move || fs::write(path, "a.md\n"))));
            Ok(())
        })
        .expect_err("a source used only by the precondition became untracked");
        assert!(error.to_string().contains("a.md"), "{error}");
        assert_eq!(fs::read(root.join("notes.md"))?, SOURCE);
        fs::write(&ignore, "")?;
        for changed in ["a.md", "unused.md"] {
            let result = attempt(&project, reviewed, |edit| {
                let observed = edit
                    .references()
                    .expect("reference observations")
                    .observations()
                    .map(|(file, _)| file)
                    .collect::<Vec<_>>();
                assert_eq!(observed, ["a.md"]);
                fs::write(root.join(changed), "# Gone\n")
            });
            if changed == "a.md" {
                assert!(result.is_err());
                assert_eq!(fs::read(root.join("notes.md"))?, SOURCE);
                fs::write(root.join(changed), "# Target\n")?;
            } else {
                result?;
            }
        }
    }
    Ok(())
}

#[test]
fn current_priority_controls_the_rule_and_independent_errors_are_repairable() -> io::Result<()> {
    for reviewed in [false, true] {
        let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
        let root = dir.path();
        let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      priority: integer
      score: {type: integer, formula: '10 / (size(node.name) - 4)'}
      summary: {type: string, formula: 'node.name == "Design" ? null : "OK"'}
    fields: {review.priority: 3}
    requires: [review.summary]
    invariants:
      - {name: ready, formula: 'type(entity) == ardent.Tag || node.name == "Final"', message: Still pending}
    preconditions:
      set-property:
        - {name: sufficient, formula: 'entity.properties.priority >= 3', message: Priority too low}
tag-extensions:
  markdown.heading: {tags: [review]}
"#;
        for value in [2, 4] {
            fs::write(root.join(CONFIG), config)?;
            let changed = config.replace("priority: 3", &format!("priority: {value}"));
            let result = attempt(&project, reviewed, |edit| {
                assert!(
                    edit.review_notes()?
                        .iter()
                        .any(|note| note.contains("summary")),
                    "{:?}",
                    edit.review_notes()?
                );
                fs::write(root.join(CONFIG), &changed)
            });
            assert_eq!(fs::read_to_string(root.join(CONFIG))?, changed);
            if value == 2 {
                let error = result.expect_err("priority is now below 3");
                assert!(error.to_string().contains("Priority too low"), "{error}");
                settled(root)?;
            } else {
                result?;
                let report =
                    sync::run(root).map_err(|error| io::Error::other(error.to_string()))?;
                assert!(
                    report
                        .warnings
                        .iter()
                        .any(|w| w.contains(NEW) && w.contains("summary")),
                    "{:?}",
                    report.warnings
                );
                assert!(
                    report
                        .warnings
                        .iter()
                        .any(|w| w.contains(NEW) && w.contains("Still pending"))
                );
                assert!(
                    !report
                        .warnings
                        .iter()
                        .any(|w| w.contains(NEW) && w.contains("review.score"))
                );
            }
        }
    }
    Ok(())
}

#[test]
fn new_restrictions_and_lost_support_stop_an_edit_of_a_previously_unassigned_heading()
-> io::Result<()> {
    for reviewed in [false, true] {
        for change in ["tags", "provider", "policy", "source"] {
            let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
            let root = dir.path();
            let fingerprint = project.agent_outline("notes.md", SOURCE, &|| true)?.0.nodes[1]
                .fingerprint
                .clone();
            let (file, replacement) = match change {
                "tags" => {
                    fs::create_dir_all(root.join(".ardent/views/notes.md"))?;
                    (
                        TAGS,
                        format!(
                            "schema: 1\nentries:\n- anchor: {{path: '{OLD}', fingerprint: '{fingerprint}', status: confirmed}}\n  fields: {{disabled-actions: ['set-property system.root.name']}}\n"
                        ),
                    )
                }
                "provider" => (CONFIG, "schema: 1\nformats: {}\n".into()),
                "policy" => (
                    CONFIG,
                    r#"schema: 1
formats: {markdown: {}}
tag-extensions:
  markdown.heading:
    preconditions:
      set-property:
        - {name: deny, formula: 'false', message: Review first}
"#
                    .into(),
                ),
                _ => ("notes.md", "# External\n".into()),
            };
            let result = attempt(&project, reviewed, |_| {
                fs::write(root.join(file), &replacement)
            });
            assert!(result.is_err(), "{change}");
            assert_eq!(fs::read_to_string(root.join(file))?, replacement);
            assert!(!root.join(".ardent/.pending-reorder.yaml").exists());
            if file != "notes.md" {
                assert_eq!(fs::read(root.join("notes.md"))?, SOURCE);
            }
            if change == "provider" {
                fs::write(root.join(CONFIG), "schema: 1\nformats: {markdown: {}}\n")?;
            }
            resync(root)?;
            resync(root)?;
            assert!(!fs::read_to_string(root.join("notes.md"))?.contains("Design"));
        }
    }
    Ok(())
}

#[test]
fn approval_expires_when_an_unrelated_field_in_a_rewritten_view_changes() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let root = dir.path();
    let mut selected = project.select(OLD, None, None)?;
    let ActionPreview::Complete { digest, .. } =
        selected.public_preview(OLD, &request(), &|| true)?
    else {
        return Err(io::Error::other("missing review"));
    };
    selected.finish_review()?;
    let external = fs::read_to_string(root.join(LINKS))?.replace("See ", "See also ");
    fs::write(root.join(LINKS), &external)?;
    let selected = project.select(OLD, None, None)?;
    let error = selected
        .commit(&project, |selected| {
            selected.confirmed_action(OLD, &request(), &digest, &|| true)
        })
        .expect_err("the incoming link file changed");
    assert!(error.to_string().contains("links.yaml"), "{error}");
    assert_eq!(fs::read_to_string(root.join(LINKS))?, external);
    settled(root)
}

#[test]
fn an_uncommitted_heading_receipt_leaves_later_view_edits_alone() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let root = dir.path();
    resync(root)?;
    let pending = root.join(".ardent/.pending-reorder.yaml");
    let saved = root.join(".ardent/interrupted");
    let record = pending.clone();
    let backup = saved.clone();
    let error = attempt(&project, false, |_| {
        sync::actions::AFTER_HEADING_SCAN.set(Some(Box::new(move || {
            fs::copy(record, backup)?;
            Err(io::Error::other("interrupted before exchange"))
        })));
        Ok(())
    })
    .expect_err("source not exchanged");
    assert!(
        error.to_string().contains("interrupted before exchange"),
        "{error}"
    );
    fs::rename(saved, &pending)?;
    let original = fs::read_to_string(root.join(LINKS))?;
    let edit = original.replace("See ", "See also ");
    assert_ne!(edit, original);
    fs::write(root.join(LINKS), &edit)?;
    resync(root)?;
    assert_eq!(fs::read_to_string(root.join(LINKS))?, edit);
    settled(root)
}

#[test]
fn sync_finishes_a_committed_rename_once_after_expiry_and_preserves_a_new_conflict()
-> io::Result<()> {
    use ardent_eval::predicates::TEST_CLOCK;
    for conflict in [false, true] {
        let (dir, project) = fixture()?;
        let root = dir.path();
        let config = fs::read_to_string(root.join(CONFIG))?
            + r#"tag-extensions:
  markdown.heading:
    preconditions:
      set-property:
        - {name: window, formula: 'now < "2026-12-18T00:00:00+00:00"', message: Window closed}
"#;
        fs::write(root.join(CONFIG), config)?;
        resync(root)?;
        let before = snapshot(root)?;
        let selected = project.select(OLD, None, None)?;
        TEST_CLOCK.set(Some(
            "2026-12-17T23:59:59+00:00[UTC]".parse().expect("before"),
        ));
        let result = selected.commit(&project, |selected| {
            let edit = selected
                .preview_action(OLD, &request(), &|| true)?
                .require_complete()?;
            sync::actions::AFTER_HEADING_SOURCE.set(Some(Box::new(|| {
                Err(io::Error::other("Interrupted after source exchange"))
            })));
            Ok(edit)
        });
        TEST_CLOCK.set(None);
        let (created, _, _) = result?;
        assert_eq!(created.node_path, NEW);
        assert!(created.refresh_error.is_some());
        let pending = root.join(".ardent/.pending-reorder.yaml");
        assert!(fs::read_to_string(&pending)?.contains("schema: 1"));
        assert_eq!(fs::read_to_string(root.join(TAGS))?, before[2]);
        let committed = fs::read(root.join("notes.md"))?;
        assert_eq!(committed, b"# Design\n## Child\n");
        if conflict {
            let record = fs::read_to_string(&pending)?;
            let last = record
                .lines()
                .rfind(|line| line.contains("links.yaml") && line.ends_with(':'))
                .expect("last replacement");
            let (prefix, _) = record.rsplit_once(last).expect("replacement line");
            fs::write(&pending, prefix)?;
            let message = match sync::run(root) {
                Err(error) => error.to_string(),
                Ok(report) => report.errors.join(" "),
            };
            assert!(
                message.contains("incomplete or damaged heading plan"),
                "{message}"
            );
            assert_eq!(fs::read_to_string(&pending)?, prefix);
            assert_eq!(fs::read_to_string(root.join(TAGS))?, before[2]);
            fs::write(&pending, record)?;
            let edit = format!("{}\n# External\n", before[3]);
            fs::write(root.join(LINKS), &edit)?;
            let message = match sync::run(root) {
                Err(error) => error.to_string(),
                Ok(report) => report.errors.join(" "),
            };
            assert!(message.contains("links.yaml"), "{message}");
            assert!(pending.exists());
            assert_eq!(fs::read_to_string(root.join(LINKS))?, edit);
            fs::write(root.join(LINKS), &before[3])?;
        }
        TEST_CLOCK.set(Some(
            "2026-12-18T00:00:00+00:00[UTC]".parse().expect("expiry"),
        ));
        let result = resync(root);
        TEST_CLOCK.set(None);
        result?;
        assert!(!pending.exists());
        let finished = snapshot(root)?;
        assert!(finished.iter().skip(1).all(|text| text.contains(NEW)));
        resync(root)?;
        assert_eq!(snapshot(root)?, finished);
        assert_eq!(fs::read(root.join("notes.md"))?, committed);
    }
    Ok(())
}

#[test]
fn a_stale_structure_does_not_decide_whether_an_assignment_still_has_an_owner() -> io::Result<()> {
    for reviewed in [false, true] {
        let source = b"# Plan\n\noriginal body\n";
        let (dir, project) = format_project("markdown", "notes.md", source)?;
        let root = dir.path();
        let other = root.join("other.md");
        let body = "# Existing\n\noriginal body\n";
        fs::write(&other, body)?;
        fs::write(
            root.join(CONFIG),
            "schema: 1\nformats: {markdown: {}}\ntag-definitions: {review: {}}\n",
        )?;
        let fp = &project.agent_outline("notes.md", source, &|| true)?.0.nodes[1].fingerprint;
        let view = root.join(".ardent/views/other.md/@tags.yaml");
        fs::create_dir_all(view.parent().expect("view directory"))?;
        fs::write(
            &view,
            format!(
                "schema: 1\nentries:\n- anchor: {{path: 'other.md#Existing', fingerprint: '{fp}', status: confirmed}}\n  fields: {{tags: [review]}}\n"
            ),
        )?;
        let saved = fs::read(&view)?;
        let error = attempt(&project, reviewed, |_| {
            fs::write(&other, "# Gone\n\nchanged\n")
        })
        .expect_err("owner disappeared");
        assert!(error.to_string().contains("tag assignment"), "{error}");
        assert_eq!(fs::read(&view)?, saved);
        assert_eq!(fs::read(root.join("notes.md"))?, source);
        fs::write(&other, body)?;
        attempt(&project, reviewed, |_| {
            fs::write(&other, format!("{body}\n# Elsewhere\n"))
        })?;
    }
    Ok(())
}

#[test]
fn command_rechecks_the_reference_owner_before_the_source_exchange() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let root = dir.path();
    let config = fs::read_to_string(root.join(CONFIG))?
        + r#"tag-extensions:
  markdown.heading:
    invariants:
      - {name: valid, formula: 'node.name != "Index" || size(children) == 0', message: Index must be empty}
"#;
    fs::write(root.join(CONFIG), config)?;
    let selected = project.select(OLD, None, None)?;
    let before = snapshot(root)?;
    let error = selected
        .commit(&project, |selected| {
            let edit = selected.test_heading_command(OLD, "Design")?;
            fs::write(root.join("other.md"), "# Index\n## Added\n# Neighbor\n")?;
            Ok(edit)
        })
        .expect_err("the incoming reference owner became invalid");
    assert!(error.to_string().contains("Index must be empty"), "{error}");
    assert_eq!(snapshot(root)?, before);
    settled(root)
}

#[test]
fn a_second_review_uses_the_projected_heading_and_rewritten_references() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let root = dir.path();
    resync(root)?;
    let links = root.join(LINKS);
    fs::write(
        &links,
        "schema: 1\nentries:\n- anchor: {path: 'other.md#Index', fingerprint: '71c2da85dbcc1b10', status: confirmed}\n  fields: {note: 'See @[notes.md#Plan]'}\n",
    )?;
    let before = snapshot(root)?;
    let plan = serde_json::from_value::<Plan>(json!({"steps":[
        {"reason":"Rename heading","verb":"set-property","target":{"node_path":OLD},"arguments":["name","Design"]},
        {"reason":"Revise heading","verb":"set-property","target":{"step":1},"arguments":["name","Final"]}
    ]}))?;
    let mut observed = BTreeMap::from([("notes.md".into(), structure::content_hash(SOURCE))]);
    let plan = plan.review(&project, &mut observed, &|| true)?;
    let review = plan.review_steps();
    let notes = &review[1].details;
    assert!(
        notes
            .iter()
            .any(|note| note.contains("notes.md#Design → notes.md#Final"))
    );
    assert!(notes.iter().any(|note| note.contains("links.yaml")));
    assert!(notes.iter().any(|note| note.contains("config.yaml")));
    assert_eq!(snapshot(root)?, before);
    plan.execute(&project, observed, &|| true, &|_, _| {})?;
    let published = fs::read_to_string(&links)?;
    for item in ["id:", "created:", "@[notes.md#Final]"] {
        assert!(published.contains(item), "{published}");
    }
    resync(root)?;
    assert_eq!(fs::read_to_string(links)?, published);
    Ok(())
}

#[test]
fn a_valid_command_may_introduce_a_calculation_error() -> io::Result<()> {
    let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
    let root = dir.path();
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      score: {type: integer, formula: '10 / (size(node.name) - 6)'}
      priority: integer
    fields: {review.priority: 3}
    invariants:
      - {name: valid, formula: 'type(entity) != ardent.Tag', message: Independent tag error}
    preconditions:
      set-property:
        - {name: ready, formula: 'entity.properties.priority >= 3', message: Priority too low}
tag-extensions:
  markdown.heading: {tags: [review]}
"#;
    fs::write(root.join(CONFIG), config)?;
    let selected = project.select(OLD, None, None)?;
    let (created, _, _) = selected.commit(&project, |selected| {
        selected.test_heading_command(OLD, "Design")
    })?;
    assert_eq!(created.node_path, NEW);
    assert_eq!(fs::read_to_string(root.join(CONFIG))?, config);
    let mut selected = project.select(NEW, None, None)?;
    let error = selected
        .test_heading_command(NEW, "Good")
        .err()
        .expect("broken optional calculation");
    assert!(error.to_string().contains("review.score"), "{error}");
    selected.finish_review()?;
    project.set_property_at(NEW, None, "system.root.name", "Good")?;
    assert_eq!(
        fs::read_to_string(root.join("notes.md"))?,
        "# Good\n## Child\n"
    );
    Ok(())
}

#[test]
fn an_exchange_of_identical_siblings_invalidates_the_original_positions() -> io::Result<()> {
    for reviewed in [false, true] {
        let source = b"# Plan\n# Plan\n";
        let (dir, project) = format_project("markdown", "notes.md", source)?;
        let root = dir.path();
        let path = "notes.md#Plan.1";
        let views = root.join(".ardent/views/notes.md");
        fs::create_dir_all(&views)?;
        let view = views.join("comments.yaml");
        let text = "schema: 1\nentries:\n- id: 4k2m9qx7tb\n  anchor: {path: 'notes.md#Plan.1', fingerprint: '0000000000000000', status: confirmed}\n  fields: {note: first}\n- id: 5k2m9qx7tb\n  anchor: {path: 'notes.md#Plan.2', fingerprint: '0000000000000000', status: confirmed}\n  fields: {note: second}\n";
        fs::write(&view, text)?;
        resync(root)?;
        let current = fs::read_to_string(&view)?;
        let swapped = current
            .replace("Plan.1", "TEMP")
            .replace("Plan.2", "Plan.1")
            .replace("TEMP", "Plan.2");
        let mut selected = project.select(path, None, None)?;
        let ActionPreview::Complete { digest, .. } =
            selected.public_preview(path, &request(), &|| true)?
        else {
            return Err(io::Error::other("missing review"));
        };
        let result = selected.commit(&project, |selected| {
            let edit = if reviewed {
                selected.confirmed_action(path, &request(), &digest, &|| true)?
            } else {
                selected
                    .preview_action(path, &request(), &|| true)?
                    .require_complete()?
            };
            fs::write(&view, &swapped)?;
            Ok(edit)
        });
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&view)?, swapped);
        assert_eq!(fs::read(root.join("notes.md"))?, source);
        assert!(!root.join(".ardent/.pending-reorder.yaml").exists());
        resync(root)?;
        resync(root)?;
        assert_eq!(fs::read(root.join("notes.md"))?, source);
        project.set_property_at(path, None, "name", "Design")?;
        let saved = fs::read_to_string(&view)?;
        assert!(
            saved.contains(NEW) && saved.contains(OLD) && !saved.contains("Plan.2"),
            "{saved}"
        );
    }
    Ok(())
}

fn review(project: &Project, path: &str) -> io::Result<(String, Vec<String>)> {
    let mut selected = project.select(path, None, None)?;
    let ActionPreview::Complete { digest, notes, .. } =
        selected.public_preview(path, &request(), &|| true)?
    else {
        return Err(io::Error::other("missing heading review"));
    };
    selected.finish_review()?;
    Ok((digest, notes))
}

#[test]
fn edits_during_final_evaluation_stop_the_exchange_and_clear_the_receipt() -> io::Result<()> {
    for (reviewed, file) in [
        (true, ".ardent/views/other.md/more.yaml"),
        (false, LINKS),
        (true, TAGS),
    ] {
        let (dir, project) = if file == TAGS {
            format_project("markdown", "notes.md", SOURCE)?
        } else {
            fixture()?
        };
        let root = dir.path();
        resync(root)?;
        let location = root.join(file);
        fs::create_dir_all(location.parent().expect("view directory"))?;
        let text = match file {
            TAGS => format!(
                "schema: 1\nentries:\n- anchor: {{path: '{OLD}', fingerprint: '2bc74ace523e7329', status: confirmed}}\n  fields: {{disabled-actions: ['set-property system.root.name']}}\n"
            ),
            LINKS => fs::read_to_string(&location)? + "\n# another editor\n",
            _ => fs::read_to_string(root.join(LINKS))?.replace("5k2m9qx7tb", "6k2m9qx7tb"),
        };
        let external = text.clone();
        let result = attempt(&project, reviewed, |_| {
            sync::actions::BEFORE_HEADING_WRITE
                .set(Some(Box::new(move || fs::write(location, external))));
            Ok(())
        });
        assert!(result.is_err(), "{file}");
        assert_eq!(fs::read_to_string(root.join(file))?, text);
        settled(root)?;
    }
    Ok(())
}

#[test]
fn destination_assignments_change_review_and_cannot_collide_with_a_moved_assignment()
-> io::Result<()> {
    let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
    let root = dir.path();
    fs::write(
        root.join(CONFIG),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      priority: integer
    invariants:
      - {name: ready, formula: 'type(entity) == ardent.Tag || entity.properties.priority >= 3', message: Priority too low}
"#,
    )?;
    resync(root)?;
    let (original, _) = review(&project, OLD)?;
    let view = root.join(TAGS);
    fs::create_dir_all(view.parent().expect("view directory"))?;
    let orphan = r#"schema: 1
entries:
- id: 5k2m9qx7tb
  created: 2026-11-29T08:00:00Z
  anchor: {path: 'notes.md#Design', fingerprint: '0000000000000000', status: orphan}
  fields: {tags: [review], review.priority: 2}
"#;
    let foreign = root.join(".ardent/views/other.md/@tags.yaml");
    fs::write(root.join("other.md"), "# Index\n")?;
    fs::create_dir_all(foreign.parent().expect("foreign view directory"))?;
    fs::write(&foreign, orphan)?;
    resync(root)?;
    let (foreign_digest, notes) = review(&project, OLD)?;
    assert!(
        notes.iter().any(|note| note.contains("Priority too low")),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|note| note.contains(TAGS.trim_start_matches(".ardent/"))
                && note.contains("other.md")),
        "{notes:?}"
    );
    assert!(!view.exists());
    fs::write(&view, "schema: 1\nentries: []\n")?;
    let (existing, _) = review(&project, OLD)?;
    assert_ne!(existing, foreign_digest);
    fs::write(&view, "schema: 1\nentries: []\n# external edit\n")?;
    assert_ne!(review(&project, OLD)?.0, existing);
    fs::rename(&foreign, &view)?;
    resync(root)?;
    let (current, notes) = review(&project, OLD)?;
    assert_ne!(original, current);
    for expected in ["reattach", "review.priority", "Priority too low"] {
        assert!(
            notes.iter().any(|note| note.contains(expected)),
            "{notes:?}"
        );
    }
    let failure = notes
        .iter()
        .find(|note| note.contains("Priority too low"))
        .expect("invariant");
    assert_eq!(failure.matches(NEW).count(), 1);
    assert_eq!(failure.matches("#review.ready").count(), 1);
    let stale = project
        .select(OLD, None, None)?
        .confirmed_action(OLD, &request(), &original, &|| true)
        .err()
        .expect("stale review");
    assert!(stale.to_string().contains("@tags.yaml"), "{stale}");
    let both = format!(
        "{orphan}- id: 4k2m9qx7tb\n  created: 2026-11-29T08:00:00Z\n  anchor: {{path: '{OLD}', fingerprint: '2bc74ace523e7329', status: confirmed}}\n  fields: {{tags: [review], review.priority: 4}}\n"
    );
    fs::write(&view, &both)?;
    let err = project
        .set_property_at(OLD, None, "name", "Design")
        .err()
        .expect("conflicting assignment");
    assert!(
        err.to_string().contains("Multiple @tags.yaml entries"),
        "{err}"
    );
    assert_eq!(fs::read_to_string(&view)?, both);
    settled(root)?;
    fs::write(&view, orphan)?;
    project.set_property_at(OLD, None, "name", "Design")?;
    resync(root)?;
    assert!(fs::read_to_string(view)?.contains("status: confirmed"));
    Ok(())
}

#[test]
fn invariant_reads_the_stored_deadline_without_any_preconditions() -> io::Result<()> {
    let (dir, project) = format_project("markdown", "a.md", b"# Plan\n\n- [ ] Task\n")?;
    let root = dir.path();
    super::install_deadline(&root.join(".ardent"), "a.md#Plan/list.1/item.1")?;
    fs::write(
        root.join(CONFIG),
        r#"schema: 1
formats: {markdown: {}}
views: {markdown-task: {}}
tag-extensions:
  markdown.checkbox:
    invariants:
      - {name: ready, formula: 'has(node.properties.deadline)', message: Need a deadline}
"#,
    )?;
    resync(root)?;
    let path = "a.md#Plan";
    let (_, notes) = review(&project, path)?;
    assert!(
        !notes.iter().any(|note| note.contains("Need a deadline")),
        "{notes:?}"
    );
    project
        .select(path, None, None)?
        .test_heading_command(path, "Design")?;
    Ok(())
}

#[test]
fn retained_entries_rewrite_links_without_requiring_a_live_owner() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let root = dir.path();
    resync(root)?;
    project.delete_at("other.md#Index", None, None)?;
    resync(root)?;
    attempt(&project, true, |_| Ok(()))?;
    resync(root)?;
    let links = fs::read_to_string(root.join(LINKS))?;
    assert!(
        links.contains("#deleted/") && links.contains(NEW),
        "{links}"
    );
    Ok(())
}

#[test]
fn a_new_reference_to_an_unrelated_numbered_item_keeps_the_review_valid() -> io::Result<()> {
    use ardent_core::actions::SourceActions;
    let (dir, mut project) = fixture()?;
    let root = dir.path();
    let source = b"# Plan\n## Child\n# Elsewhere\n\n- a\n- b\n";
    fs::write(root.join("notes.md"), source)?;
    resync(root)?;
    let (_, revision) = project.agent_outline("notes.md", source, &|| true)?;
    let (digest, _) = review(&project, OLD)?;
    let extra = fs::read_to_string(root.join(LINKS))?
        .replace("5k2m9qx7tb", "6k2m9qx7tb")
        .replace(OLD, "notes.md#Elsewhere/list.1/item.1");
    fs::write(root.join(".ardent/views/other.md/extra.yaml"), extra)?;
    resync(root)?;
    assert_ne!(
        revision,
        project.agent_outline("notes.md", source, &|| true)?.1
    );
    assert_eq!(digest, review(&project, OLD)?.0);
    project.execute_preview(OLD, &revision, &request(), &digest)?;
    assert!(fs::read_to_string(root.join("notes.md"))?.starts_with("# Design"));
    Ok(())
}

#[test]
fn large_notes_are_summarized_but_the_whole_field_binds_approval() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let root = dir.path();
    let view = root.join(".ardent/views/notes.md/comments.yaml");
    let comment = |letter: &str| {
        format!(
            "schema: 1\nentries:\n- id: 6k2m9qx7tb\n  anchor: {{path: '{OLD}', fingerprint: '2bc74ace523e7329', status: confirmed}}\n  fields: {{note: '{}'}}\n",
            letter.repeat(65536)
        )
    };
    fs::write(&view, comment("x"))?;
    let (digest, notes) = review(&project, OLD)?;
    assert!(notes.iter().any(|note| note.contains("65536 characters")));
    assert!(notes.iter().all(|note| note.len() < 500));
    fs::write(view, comment("y"))?;
    assert_ne!(digest, review(&project, OLD)?.0);
    Ok(())
}

#[test]
fn a_wide_subtree_keeps_the_last_descendants_error() -> io::Result<()> {
    let mut source = String::from("# Plan\n");
    for i in 1..=128 {
        source.push_str(&format!("## Child{i}\n"));
    }
    let (dir, project) = format_project("markdown", "notes.md", source.as_bytes())?;
    fs::write(
        dir.path().join(CONFIG),
        r#"schema: 1
formats: {markdown: {}}
tag-extensions:
  markdown.heading:
    invariants:
      - {name: title, formula: 'node.name != "Child128"', message: Change the title}
"#,
    )?;
    let (_, notes) = review(&project, OLD)?;
    assert!(
        notes
            .iter()
            .any(|note| note.contains("Design/Child128") && note.contains("Change the title")),
        "{notes:?}"
    );
    let mut selected = project.select(OLD, None, None)?;
    let error = selected
        .test_heading_command(OLD, "Design")
        .err()
        .expect("invalid last descendant");
    assert!(error.to_string().contains("Plan/Child128"), "{error}");
    Ok(())
}

#[test]
fn command_stops_if_a_reference_owner_gains_an_invalid_assignment_during_validation()
-> io::Result<()> {
    let (dir, project) = fixture()?;
    let root = dir.path();
    let config = fs::read_to_string(root.join(CONFIG))?
        + r#"  blocked:
    invariants:
      - {name: ready, formula: 'type(entity) == ardent.Tag', message: Owner is blocked}
"#;
    fs::write(root.join(CONFIG), config)?;
    resync(root)?;
    let path = root.join(".ardent/views/other.md/@tags.yaml");
    let (outline, _) =
        project.agent_outline("other.md", &fs::read(root.join("other.md"))?, &|| true)?;
    let fingerprint = &outline.nodes[1].fingerprint;
    let text = format!(
        "schema: 1\nentries:\n- id: 6k2m9qx7tb\n  created: 2026-11-29T08:00:00Z\n  anchor: {{path: 'other.md#Index', fingerprint: '{fingerprint}', status: confirmed}}\n  fields: {{tags: [blocked]}}\n"
    );
    let before = snapshot(root)?;
    let selected = project.select(OLD, None, None)?;
    let result = selected.commit(&project, |selected| {
        let edit = selected.test_heading_command(OLD, "Design")?;
        sync::actions::BEFORE_HEADING_WRITE.set(Some(Box::new(move || fs::write(path, text))));
        Ok(edit)
    });
    let failure = result.expect_err("late assignment must stop the command");
    assert!(failure.to_string().contains("@tags.yaml"), "{failure}");
    assert_eq!(snapshot(root)?, before);
    settled(root)?;
    let error = project
        .select(OLD, None, None)?
        .test_heading_command(OLD, "Design")
        .err()
        .expect("invalid reference owner");
    assert!(error.to_string().contains("Owner is blocked"), "{error}");
    Ok(())
}

#[test]
fn assignments_on_a_required_child_cannot_collide_after_a_rename() -> io::Result<()> {
    let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
    let root = dir.path();
    fs::write(
        root.join(CONFIG),
        "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  review: {children: [approval]}\n  priority: {properties: {score: integer}}\n",
    )?;
    fs::create_dir_all(root.join(".ardent/views/notes.md"))?;
    fs::write(
        root.join(TAGS),
        r#"schema: 1
entries:
- id: 5k2m9qx7tb
  created: 2026-11-29T08:00:00Z
  anchor: {path: 'notes.md#Plan', fingerprint: '2bc74ace523e7329', status: confirmed}
  fields: {tags: [review]}
- id: 6k2m9qx7tb
  created: 2026-11-29T08:00:00Z
  anchor: {path: 'notes.md#Plan/approval', fingerprint: 'af1349b9f5f9a1a6', status: confirmed}
  fields: {tags: [priority], priority.score: 4}
- id: 7k2m9qx7tb
  created: 2026-11-29T08:00:00Z
  anchor: {path: 'notes.md#Design/approval', fingerprint: '0000000000000000', status: orphan}
  fields: {tags: [priority], priority.score: 2}
"#,
    )?;
    resync(root)?;
    let before = fs::read(root.join(TAGS))?;
    for reviewed in [false, true] {
        let error =
            attempt(&project, reviewed, |_| Ok(())).expect_err("duplicate child assignment");
        assert!(
            error.to_string().contains("Multiple @tags.yaml entries"),
            "{error}"
        );
        assert_eq!(fs::read(root.join(TAGS))?, before);
    }
    settled(root)
}

#[test]
fn a_new_reference_to_the_destination_invalidates_approval_and_publication() -> io::Result<()> {
    let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
    let root = dir.path();
    fs::write(root.join("other.md"), "# Index\n")?;
    resync(root)?;
    let (original, _) = review(&project, OLD)?;
    let links = root.join(LINKS);
    fs::create_dir_all(links.parent().expect("view directory"))?;
    let text = r#"schema: 1
entries:
- id: 5k2m9qx7tb
  created: 2026-11-29T08:00:00Z
  anchor: {path: 'other.md#Index', fingerprint: '0000000000000000', status: confirmed}
  fields: {note: 'See @[notes.md#Design]'}
"#;
    let result = attempt(&project, true, |_| {
        sync::actions::BEFORE_HEADING_WRITE.set(Some(Box::new(move || fs::write(links, text))));
        Ok(())
    });
    assert!(result.is_err());
    assert_eq!(fs::read_to_string(root.join(LINKS))?, text);
    settled(root)?;
    let (current, notes) = review(&project, OLD)?;
    assert_ne!(original, current);
    assert!(
        notes
            .iter()
            .any(|note| note.contains("links.yaml") && note.contains("update references")),
        "{notes:?}"
    );
    let changed = fs::read_to_string(root.join(LINKS))? + "# external edit\n";
    fs::write(root.join(LINKS), changed)?;
    assert_ne!(review(&project, OLD)?.0, current);
    Ok(())
}

#[test]
fn foreign_fingerprint_owners_must_survive_validation() -> io::Result<()> {
    let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
    let root = dir.path();
    let owner = root.join("foreign.md");
    fs::write(&owner, "# Existing\n## Child\n")?;
    fs::create_dir_all(root.join(".ardent/views/foreign.md"))?;
    let view = root.join(".ardent/views/foreign.md/@tags.yaml");
    let assignment = r#"schema: 1
entries:
- id: 8k2m9qx7tb
  created: 2026-11-29T08:00:00Z
  anchor: {path: 'foreign.md#Existing', fingerprint: '2bc74ace523e7329', status: confirmed}
  fields: {disabled-actions: ['set-property system.root.name']}
"#;
    resync(root)?;
    let external = owner.clone();
    let result = attempt(&project, false, |_| {
        sync::actions::BEFORE_HEADING_WRITE.set(Some(Box::new(move || {
            fs::write(external, "# Gone\n\nchanged\n")?;
            fs::write(view, assignment)
        })));
        Ok(())
    });
    let error = result.expect_err("an unowned assignment appeared");
    assert!(error.to_string().contains("tag assignment"), "{error}");
    assert_eq!(fs::read(root.join("notes.md"))?, SOURCE);
    sync::creation_store::require_settled(root)?;
    fs::write(&owner, "# Existing\n## Child\n")?;
    resync(root)?;
    let ignore = root.join(".gitignore");
    let result = attempt(&project, true, |_| {
        sync::actions::BEFORE_HEADING_WRITE
            .set(Some(Box::new(move || fs::write(ignore, "foreign.md\n"))));
        Ok(())
    });
    let error = result.expect_err("the other owner stopped being tracked");
    assert!(error.to_string().contains("foreign.md"), "{error}");
    fs::write(root.join(".gitignore"), "")?;
    settled(root)?;
    let result = attempt(&project, true, |_| {
        sync::actions::BEFORE_HEADING_WRITE.set(Some(Box::new(move || {
            fs::write(owner, "# Gone\n\nchanged\n")
        })));
        Ok(())
    });
    let error = result.expect_err("the other owner disappeared");
    assert!(error.to_string().contains("foreign.md"), "{error}");
    settled(root)
}

#[test]
fn the_source_must_still_be_tracked_by_the_approved_provider() -> io::Result<()> {
    for ignored in [true, false] {
        let (dir, project) = fixture()?;
        let root = dir.path();
        resync(root)?;
        let ignore = root.join(".gitignore");
        let provider = root.join(".ardent/plugins/markdown/format.wasm");
        let result = attempt(&project, ignored, |_| {
            let ignore = ignore.clone();
            let provider = provider.clone();
            sync::actions::BEFORE_HEADING_WRITE.set(Some(Box::new(move || {
                if ignored {
                    fs::write(ignore, "notes.md\n")
                } else {
                    fs::rename(&provider, provider.with_extension("offline"))
                }
            })));
            Ok(())
        });
        if ignored {
            fs::write(ignore, "")?;
        } else {
            fs::rename(provider.with_extension("offline"), provider)?;
        }
        assert!(result.is_err());
        settled(root)?;
    }
    Ok(())
}

#[test]
fn preview_reports_errors_on_children_supplied_only_after_reattachment() -> io::Result<()> {
    let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
    let root = dir.path();
    fs::write(
        root.join(CONFIG),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review: {children: [approval]}
  priority:
    properties:
      score: integer
    invariants:
      - {name: ready, formula: 'type(entity) == ardent.Tag || entity.properties.score >= 3', message: Priority too low}
"#,
    )?;
    fs::create_dir_all(root.join(".ardent/views/notes.md"))?;
    fs::write(
        root.join(TAGS),
        r#"schema: 1
entries:
- id: 5k2m9qx7tb
  created: 2026-11-29T08:00:00Z
  anchor: {path: 'notes.md#Design', fingerprint: '0000000000000000', status: orphan}
  fields: {tags: [review]}
- id: 7k2m9qx7tb
  created: 2026-11-29T08:00:00Z
  anchor: {path: 'notes.md#Design/approval', fingerprint: '0000000000000000', status: orphan}
  fields: {tags: [priority], priority.score: 2}
"#,
    )?;
    let config = fs::read_to_string(root.join(CONFIG))?;
    fs::write(
        root.join(CONFIG),
        config.replace("review: {children: [approval]}", "review: {}"),
    )?;
    resync(root)?;
    let (original, _) = review(&project, OLD)?;
    let error = attempt(&project, true, |_| fs::write(root.join(CONFIG), &config))
        .expect_err("a child appeared after the approved edit was prepared");
    assert!(error.to_string().contains("config.yaml"), "{error}");
    settled(root)?;
    let (updated, notes) = review(&project, OLD)?;
    assert_ne!(original, updated);
    assert!(
        project
            .select(OLD, None, None)?
            .confirmed_action(OLD, &request(), &original, &|| true)
            .is_err()
    );
    assert!(
        notes
            .iter()
            .any(|note| note.contains("notes.md#Design/approval")
                && note.contains("Priority too low")),
        "{notes:?}"
    );
    assert_eq!(fs::read(root.join("notes.md"))?, SOURCE);
    Ok(())
}

#[test]
fn a_manifest_only_change_cannot_bypass_a_new_precondition() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let root = dir.path();
    resync(root)?;
    let manifest = root.join(".ardent/plugins/markdown/plugin.yaml");
    let text = fs::read_to_string(&manifest)?.replace(
        r#"  "heading":"#,
        r#"  "heading":
    preconditions:
      set-property:
        - {name: locked, formula: 'false', message: Provider forbids edits}"#,
    );
    let error = attempt(&project, true, |_| {
        sync::actions::AFTER_HEADING_SCAN.set(Some(Box::new(move || fs::write(manifest, text))));
        Ok(())
    })
    .expect_err("the format changed");
    assert!(
        error.to_string().contains("format provider changed"),
        "{error}"
    );
    let denied = review(&project, OLD).expect_err("the new rule must apply");
    assert!(
        denied.to_string().contains("Provider forbids edits"),
        "{denied}"
    );
    settled(root)
}

#[test]
fn a_time_branch_cannot_authorize_a_new_unverified_read() -> io::Result<()> {
    use ardent_eval::predicates::TEST_CLOCK;
    let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
    let root = dir.path();
    fs::write(root.join("other.md"), "# Index\n")?;
    fs::write(
        root.join(CONFIG),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      link: {type: reference, formula: '"@[other.md#Index]"'}
    preconditions:
      set-property:
        - {name: window, formula: 'now < "2026-12-18T00:00:00+00:00" || has(entity.properties.link)', message: No target}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    resync(root)?;
    TEST_CLOCK.set(Some(
        "2026-12-17T23:59:59+00:00[UTC]".parse().expect("before"),
    ));
    let result = attempt(&project, true, |_| {
        sync::actions::AFTER_HEADING_SCAN.set(Some(Box::new(|| {
            TEST_CLOCK.set(Some(
                "2026-12-18T00:00:00+00:00[UTC]".parse().expect("deadline"),
            ));
            Ok(())
        })));
        Ok(())
    });
    TEST_CLOCK.set(None);
    let error = result.expect_err("the second evaluation reached a new reference");
    assert!(
        error.to_string().contains("reads different inputs"),
        "{error}"
    );
    settled(root)
}

#[test]
fn an_external_rename_cannot_hide_a_duplicate_assignment() -> io::Result<()> {
    let (dir, project) = format_project("markdown", "notes.md", b"# OldPlan\n## Child\n")?;
    let root = dir.path();
    fs::write(
        root.join(CONFIG),
        "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  review: {properties: {priority: integer}}\n",
    )?;
    fs::create_dir_all(root.join(".ardent/views/notes.md"))?;
    fs::write(
        root.join(TAGS),
        r#"schema: 1
entries:
- id: 5k2m9qx7tb
  created: 2026-11-29T08:00:00Z
  anchor: {path: 'notes.md#Design', fingerprint: '0000000000000000', status: orphan}
  fields: {tags: [review], review.priority: 2}
- id: 6k2m9qx7tb
  created: 2026-11-29T08:00:00Z
  anchor: {path: 'notes.md#OldPlan', fingerprint: '2bc74ace523e7329', status: confirmed}
  fields: {tags: [review], review.priority: 4}
"#,
    )?;
    resync(root)?;
    fs::write(root.join("notes.md"), SOURCE)?;
    let before = fs::read(root.join(TAGS))?;
    for reviewed in [false, true] {
        let error = attempt(&project, reviewed, |_| Ok(())).expect_err("duplicate assignment");
        assert!(
            error.to_string().contains("Multiple @tags.yaml entries"),
            "{error}"
        );
        assert_eq!(fs::read(root.join(TAGS))?, before);
    }
    settled(root)
}

#[test]
fn a_path_rewrite_can_also_move_between_views() -> io::Result<()> {
    let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
    let root = dir.path();
    fs::write(root.join("other.md"), "# Index\n")?;
    resync(root)?;
    fs::create_dir_all(root.join(".ardent/views/other.md"))?;
    fs::create_dir_all(root.join(".ardent/views/notes.md"))?;
    fs::write(
        root.join(LINKS),
        r#"schema: 1
entries:
- id: 5k2m9qx7tb
  created: 2026-11-29T08:00:00Z
  anchor: {path: 'notes.md#Plan', fingerprint: '2bc74ace523e7329', status: confirmed}
  fields: {note: 'Plan note'}
- id: 6k2m9qx7tb
  created: 2026-11-29T08:00:00Z
  anchor: {path: 'notes.md#Plan/Child', fingerprint: '0000000000000000', status: confirmed}
  fields: {note: 'Child note'}
"#,
    )?;
    let (digest, notes) = review(&project, OLD)?;
    assert!(
        notes
            .iter()
            .any(|note| note.contains("views/notes.md/links.yaml")),
        "{notes:?}"
    );
    let destination = root.join(".ardent/views/notes.md/links.yaml");
    let external = "schema: 1\nentries: []\n# external edit\n";
    fs::write(&destination, external)?;
    assert!(
        project
            .select(OLD, None, None)?
            .confirmed_action(OLD, &request(), &digest, &|| true)
            .is_err()
    );
    assert_eq!(fs::read_to_string(&destination)?, external);
    assert_eq!(fs::read(root.join("notes.md"))?, SOURCE);
    attempt(&project, true, |_| Ok(()))?;
    let moved = fs::read_to_string(destination)?;
    assert!(
        moved.contains(NEW) && moved.contains("notes.md#Design/Child"),
        "{moved}"
    );
    assert!(!root.join(LINKS).exists());
    resync(root)
}

#[test]
fn restored_references_remain_guarded_without_a_view_write() -> io::Result<()> {
    let (dir, project) = format_project("markdown", "notes.md", b"# Design\n## Child\n")?;
    let root = dir.path();
    let path = root.join(LINKS);
    fs::create_dir_all(path.parent().expect("view directory"))?;
    fs::write(root.join("other.md"), "# Index\n")?;
    fs::write(
        &path,
        "schema: 1
entries:
- anchor: {path: 'other.md#Index', fingerprint: '0000000000000000', status: confirmed}
  fields: {note: 'See @[notes.md#Design]'}
",
    )?;
    resync(root)?;
    let saved = fs::read_to_string(&path)?;
    fs::remove_file(&path)?;
    fs::write(root.join("notes.md"), SOURCE)?;
    resync(root)?;
    let external = saved.replace("See", "Updated");
    assert_ne!(saved, external);
    for reviewed in [false, true] {
        fs::write(&path, &saved)?;
        let file = path.clone();
        let data = external.clone();
        let result = attempt(&project, reviewed, |_| {
            sync::actions::AFTER_HEADING_SCAN.set(Some(Box::new(move || fs::write(file, data))));
            Ok(())
        });
        let error = result.expect_err("the restored reference changed after the final scan");
        assert!(error.to_string().contains("links.yaml"), "{error}");
        assert_eq!(fs::read_to_string(&path)?, external);
        assert_eq!(fs::read(root.join("notes.md"))?, SOURCE);
        sync::creation_store::require_settled(root)?;
    }
    Ok(())
}

#[test]
fn sync_only_changes_are_guarded_on_both_sides_of_the_source_exchange() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let root = dir.path();
    let extra = root.join(".ardent/views/other.md/extra.yaml");
    fs::write(
        &extra,
        fs::read_to_string(root.join(LINKS))?
            .replace(OLD, NEW)
            .replace("5k2m9qx7tb", "6k2m9qx7tb"),
    )?;
    resync(root)?;
    let original = fs::read_to_string(&extra)?;
    let external = format!("{original}\n# external edit\n");
    let change = || {
        let path = extra.clone();
        let data = external.clone();
        move || fs::write(path, data)
    };
    let result = attempt(&project, true, |_| {
        sync::actions::AFTER_HEADING_SCAN.set(Some(Box::new(change())));
        Ok(())
    });
    assert!(
        result
            .expect_err("edit after final scan")
            .to_string()
            .contains("extra.yaml")
    );
    assert_eq!(fs::read_to_string(&extra)?, external);
    assert_eq!(fs::read(root.join("notes.md"))?, SOURCE);
    sync::creation_store::require_settled(root)?;
    fs::write(&extra, original)?;
    let (created, _, _) = project
        .select(OLD, None, None)?
        .commit(&project, |selected| {
            let edit = selected
                .preview_action(OLD, &request(), &|| true)?
                .require_complete()?;
            sync::actions::AFTER_HEADING_SOURCE.set(Some(Box::new(change())));
            Ok(edit)
        })?;
    assert_eq!(created.node_path, NEW);
    assert!(
        created
            .refresh_error
            .is_some_and(|error| error.contains("extra.yaml"))
    );
    assert_eq!(fs::read_to_string(extra)?, external);
    Ok(())
}

#[test]
fn review_follows_comments_and_incoming_links_after_an_external_rename() -> io::Result<()> {
    let (dir, project) = format_project("markdown", "notes.md", b"# OldPlan\n## Child\n")?;
    let root = dir.path();
    fs::write(root.join("other.md"), "# Index\n")?;
    let comments = root.join(".ardent/views/notes.md/comments.yaml");
    let links = root.join(LINKS);
    for (file, anchor, note) in [
        (&comments, "notes.md#OldPlan", "Old comment"),
        (&links, "other.md#Index", "See @[notes.md#OldPlan]"),
    ] {
        fs::create_dir_all(file.parent().expect("view directory"))?;
        fs::write(
            file,
            format!(
                "schema: 1\nentries:\n- anchor: {{path: '{anchor}', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{note: '{note}'}}\n"
            ),
        )?;
    }
    resync(root)?;
    fs::write(root.join("notes.md"), SOURCE)?;
    let (digest, notes) = review(&project, OLD)?;
    for name in ["comments.yaml", "links.yaml"] {
        assert!(notes.iter().any(|note| note.contains(name)), "{notes:?}");
    }
    let edited = fs::read_to_string(&comments)?.replace("Old comment", "New comment");
    fs::write(&comments, &edited)?;
    assert_ne!(digest, review(&project, OLD)?.0);
    let error = attempt(&project, true, |_| {
        fs::write(&links, fs::read_to_string(&links)? + "# external edit\n")
    })
    .expect_err("the incoming link changed");
    assert!(error.to_string().contains("links.yaml"), "{error}");
    assert_eq!(fs::read(root.join("notes.md"))?, SOURCE);
    assert_eq!(fs::read_to_string(&comments)?, edited);
    attempt(&project, true, |_| Ok(()))?;
    resync(root)?;
    assert!(fs::read_to_string(&comments)?.contains(NEW));
    assert!(fs::read_to_string(&links)?.contains("See @[notes.md#Design]"));
    Ok(())
}

#[test]
fn heading_refresh_preserves_unrelated_views_and_checks_the_actual_quote() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let root = dir.path();
    resync(root)?;
    let comments = root.join(".ardent/views/notes.md/comments.yaml");
    fs::write(
        &comments,
        r#"schema: 1
entries:
- anchor: {path: 'notes.md#Plan', fingerprint: '2bc74ace523e7329', status: confirmed, quote: 'Plan', lines: 0..1}
  fields: {note: 'Plan note'}
"#,
    )?;
    let unrelated = root.join(".ardent/views/other.md/extra.yaml");
    let untouched = r#"schema: 1
entries:
- anchor: {path: 'other.md#Index', fingerprint: '0000000000000000', status: confirmed}
  fields: {note: 'unrelated'}
"#;
    fs::write(&unrelated, untouched)?;
    let digest = review(&project, OLD)?.0;
    assert_eq!(review(&project, OLD)?.0, digest);
    attempt(&project, true, |_| Ok(()))?;
    assert_eq!(fs::read_to_string(unrelated)?, untouched);
    let saved = fs::read_to_string(&comments)?;
    assert!(
        saved.contains(NEW) && saved.contains("status: unconfirmed"),
        "{saved}"
    );
    assert!(
        saved.contains("id:") && saved.contains("created:") && !saved.contains("lines:"),
        "{saved}"
    );
    resync(root)?;
    assert_eq!(fs::read_to_string(comments)?, saved);
    Ok(())
}

fn comment(root: &Path, file: &str, anchor: &str) -> io::Result<PathBuf> {
    let dir = root.join(format!(".ardent/views/{file}.md"));
    fs::create_dir_all(&dir)?;
    let path = dir.join("comments.yaml");
    fs::write(
        &path,
        format!(
            "schema: 1\nentries:\n- id: 5k2m9qx7tb\n  created: 2026-11-29T08:00:00Z\n  anchor: {{path: '{anchor}', fingerprint: '2bc74ace523e7329', status: confirmed}}\n  fields: {{note: '{file}'}}\n"
        ),
    )?;
    Ok(path)
}

#[test]
fn heading_repairs_duplicate_ids_in_sync_order_and_binds_the_owner() -> io::Result<()> {
    for (other, reviewed) in [("a", true), ("z", false)] {
        let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
        let root = dir.path();
        fs::write(root.join(format!("{other}.md")), "# Index\n")?;
        let primary = comment(root, "notes", OLD)?;
        let (digest, _) = review(&project, OLD)?;
        let duplicate = comment(root, other, &format!("{other}.md#Index"))?;
        let (changed, notes) = review(&project, OLD)?;
        assert_ne!(digest, changed);
        assert!(
            notes.iter().any(|note| note.contains("duplicate entry")),
            "{notes:?}"
        );
        attempt(&project, reviewed, |_| Ok(()))?;
        let ids = || -> io::Result<Vec<String>> {
            [&primary, &duplicate]
                .into_iter()
                .map(|path| {
                    let text = fs::read_to_string(path)?;
                    Ok(text
                        .lines()
                        .find(|line| line.contains("id:"))
                        .expect("stored id")
                        .trim()
                        .to_owned())
                })
                .collect()
        };
        let published = ids()?;
        assert_ne!(published[0], published[1]);
        assert_eq!(published[0].contains("5k2m9qx7tb"), other == "z");
        resync(root)?;
        assert_eq!(ids()?, published);
    }
    Ok(())
}

#[test]
fn unrelated_duplicates_leave_the_review_and_their_files_unchanged() -> io::Result<()> {
    let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
    let root = dir.path();
    let (digest, _) = review(&project, OLD)?;
    let a = comment(root, "a", "a.md#A")?;
    let b = comment(root, "b", "b.md#B")?;
    let before = [fs::read(&a)?, fs::read(&b)?];
    assert_eq!(review(&project, OLD)?.0, digest);
    attempt(&project, true, |_| Ok(()))?;
    assert_eq!([fs::read(a)?, fs::read(b)?], before);
    Ok(())
}

#[test]
fn fingerprint_recovery_considers_other_documents_at_review_and_commit() -> io::Result<()> {
    let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
    let root = dir.path();
    let path = comment(root, "notes", "notes.md#Earlier")?;
    let original = fs::read(&path)?;
    let (unique, _) = review(&project, OLD)?;
    assert!(
        attempt(&project, false, |_| fs::write(
            root.join("twin.md"),
            "# Design\n## Child\n"
        ))
        .is_err()
    );
    assert_eq!(fs::read(root.join("notes.md"))?, SOURCE);
    assert_eq!(fs::read(&path)?, original);
    assert_ne!(review(&project, OLD)?.0, unique);
    attempt(&project, true, |_| Ok(()))?;
    let published = fs::read_to_string(&path)?;
    for item in [NEW, "unconfirmed", "notes.md#Earlier"] {
        assert!(published.contains(item), "{published}");
    }
    resync(root)?;
    assert_eq!(fs::read_to_string(path)?, published);
    Ok(())
}

#[test]
fn review_includes_recovered_declaration_references() -> io::Result<()> {
    let (dir, project) = format_project("markdown", "notes.md", b"# Earlier\n## Child\n")?;
    let root = dir.path();
    let config = root.join(CONFIG);
    fs::write(
        &config,
        "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  review:\n    properties: {target: reference}\n    fields: {review.target: '@[notes.md#Earlier/Child]'}\n",
    )?;
    resync(root)?;
    fs::write(root.join("notes.md"), SOURCE)?;
    let (_, notes) = review(&project, OLD)?;
    assert!(
        notes
            .iter()
            .any(|note| note.contains("#review") && note.contains("config.yaml")),
        "{notes:?}"
    );
    attempt(&project, true, |_| Ok(()))?;
    let published = fs::read_to_string(&config)?;
    assert!(
        published.contains("@[notes.md#Design/Child]"),
        "{published}"
    );
    resync(root)?;
    assert_eq!(fs::read_to_string(config)?, published);
    Ok(())
}

#[test]
fn invalid_disabled_view_manifest_protects_incoming_entries() -> io::Result<()> {
    let (dir, project) = format_project("markdown", "notes.md", SOURCE)?;
    let root = dir.path();
    let package = root.join(".ardent/plugins/tasks");
    let install_invalid = || -> io::Result<()> {
        fs::create_dir_all(&package)?;
        fs::write(
            package.join("plugin.yaml"),
            "schema: 1\nname: tasks\nversion: '1'\nkind: view\ncomponent: view.wasm\nwritable_fields: {deadline: unknown}\n",
        )?;
        Ok(())
    };
    let path = root.join(".ardent/views/other.md/tasks.yaml");
    fs::create_dir_all(path.parent().expect("view directory"))?;
    let original = "schema: 1\nentries:\n- anchor: {path: 'notes.md#Design', fingerprint: '0000000000000000', status: orphan}\n  fields: {deadline: late}\n";
    fs::write(&path, original)?;
    for reviewed in [false, true] {
        let error = attempt(&project, reviewed, |_| install_invalid()).expect_err("protected view");
        assert!(error.to_string().contains("tasks.yaml"), "{error}");
        assert_eq!(fs::read_to_string(&path)?, original);
        assert_eq!(fs::read(root.join("notes.md"))?, SOURCE);
    }
    Ok(())
}

#[test]
fn plugin_normalization_uses_the_proposed_project_snapshot() -> io::Result<()> {
    let (dir, project) = format_project("markdown", "notes.md", b"# Plan\n")?;
    let root = dir.path();
    fs::write(root.join("other.md"), "# Index\n")?;
    fs::write(
        root.join(CONFIG),
        "schema: 1\nformats: {markdown: {}}\nviews: {test-view: {}}\n",
    )?;
    let package = root.join(".ardent/plugins/test-view");
    fs::create_dir_all(&package)?;
    fs::write(
        package.join("plugin.yaml"),
        "schema: 1\nname: test-view\nversion: 0.1.0\nkind: view\ncomponent: view.wasm\n",
    )?;
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../ardent-format/tests/components/test-view.wasm"),
        package.join("view.wasm"),
    )?;
    let path = root.join(".ardent/views/other.md/test-view.yaml");
    fs::create_dir_all(path.parent().expect("view directory"))?;
    fs::write(
        &path,
        "schema: 1\nentries:\n- anchor: {path: 'other.md#Index', fingerprint: '0000000000000000', status: confirmed}\n  fields: {text: 'Read @[notes.md#Plan]', file: notes.md}\n",
    )?;
    resync(root)?;
    let unrelated = root.join(".ardent/views/unrelated.md/test-view.yaml");
    fs::create_dir_all(unrelated.parent().expect("view directory"))?;
    let invalid = "schema: 1\nentries:\n- anchor: {path: 'unrelated.md#Page', fingerprint: '0000000000000000', status: confirmed}\n  fields: {expect-label: absent}\n";
    fs::write(&unrelated, invalid)?;
    attempt(&project, true, |_| Ok(()))?;
    assert_eq!(fs::read_to_string(&unrelated)?, invalid);
    fs::remove_file(unrelated)?;
    let published = fs::read_to_string(&path)?;
    assert!(published.contains(NEW), "{published}");
    assert!(
        published
            .lines()
            .any(|line| line.contains("last-label:") && line.contains("Design")),
        "{published}"
    );
    resync(root)?;
    assert_eq!(fs::read_to_string(path)?, published);
    Ok(())
}

#[test]
fn interrupted_rename_keeps_the_only_fingerprint_and_reviewed_entry_ids() -> io::Result<()> {
    use ardent_core::view::ViewFile;

    let source = b"# Plan\n\nunique parent\n## Child\n\nunique old heading body\n";
    let (dir, project) = format_project("markdown", "notes.md", source)?;
    let root = dir.path();
    let path = root.join(".ardent/views/notes.md/comments.yaml");
    fs::create_dir_all(path.parent().expect("view directory"))?;
    let entry = |note: &str| {
        format!(
            "  - anchor: {{path: '{OLD}', fingerprint: '0000000000000000', status: confirmed}}\n    fields: {{note: '{note}'}}\n"
        )
    };
    fs::write(
        &path,
        format!(
            "schema: 1\nentries:\n{}",
            entry("See @[notes.md#Plan/Child]")
        ),
    )?;
    resync(root)?;
    let mut comments = fs::read_to_string(&path)?.replace("See @[notes.md#Plan/Child]", "No links");
    assert!(comments.contains("path: notes.md#Plan/Child"));
    for label in ["A", "B", "C", "D", "E", "F"] {
        comments.push_str(&entry(label));
    }
    fs::write(&path, comments)?;
    fs::write(
        root.join(CONFIG),
        "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  review:\n    properties: {target: reference}\n    fields: {review.target: '@[notes.md#Plan/Child]'}\n",
    )?;
    fs::write(
        root.join("notes.md"),
        "# Plan\n\nunique parent\n## Renamed\n\nunique old heading body\n",
    )?;
    let (digest, notes) = review(&project, OLD)?;
    let mut ids = notes
        .iter()
        .filter_map(|note| note.split_once("assign ID ")?.1.split(',').next())
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 6, "{notes:?}");
    let original = ViewFile::from_yaml(&fs::read_to_string(&path)?).map_err(io::Error::other)?;
    ids.push(
        original.entries[0]
            .id
            .as_deref()
            .expect("existing entry ID"),
    );
    ids.sort_unstable();
    let (created, _, _) = project
        .select(OLD, None, None)?
        .commit(&project, |selected| {
            let edit = selected.confirmed_action(OLD, &request(), &digest, &|| true)?;
            sync::actions::AFTER_HEADING_SOURCE
                .set(Some(Box::new(|| Err(io::Error::other("interrupted")))));
            Ok(edit)
        })?;
    assert!(created.refresh_error.is_some());
    fs::rename(root.join(".ardent/cache"), root.join(".ardent/old-cache"))?;
    resync(root)?;
    let published = fs::read_to_string(&path)?;
    assert!(fs::read_to_string(root.join(CONFIG))?.contains("@[notes.md#Design/Renamed]"));
    let view = ViewFile::from_yaml(&published).map_err(io::Error::other)?;
    let stored = view
        .entries
        .iter()
        .map(|entry| entry.id.as_deref().expect("published ID"))
        .collect::<Vec<_>>();
    assert_eq!(stored, ids);
    resync(root)?;
    assert_eq!(fs::read_to_string(&path)?, published);
    Ok(())
}
